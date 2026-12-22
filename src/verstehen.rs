//! Eigener Code-Versteher: liest Rust-Code ohne Compiler und ohne fremde Crates.
//! Grundsatz: Ein Typ kommt nur heraus, wenn er sicher feststeht. Sonst `None`, und wer fragt, schweigt.
//!
//! Sichere Quellen: geschriebene Typen (`x: Vec<u8>`, Parameter, Struct-Felder, Rückgabetypen),
//! eindeutige Ausdrücke (`Vec::new()`, `vec![]`, `"text"`, `format!`, `String::from`), eigene Funktionen
//! mit eindeutigem Namen. Jede Bindung, deren Typ unklar ist, verdeckt trotzdem gleichnamige äußere
//! Variablen, damit nie der Typ einer anderen Variable herauskommt.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Art {
    Wort,
    Leben,
    Text,
    Zeichen,
    Zahl,
    Satz,
}

#[derive(Clone, Copy, Debug)]
pub struct Tok {
    pub art: Art,
    pub von: usize,
    pub bis: usize,
}

/// Satzzeichen aus mehreren Zeichen. `<`/`>` bleiben einzeln, sonst stört `Vec<Vec<u8>>` beim Zählen.
const MEHR: [&str; 9] = ["..=", "::", "->", "=>", "..", "==", "!=", "&&", "||"];

/// Zerlegt Rust-Code in Tokens. Kommentare fallen weg, Strings und Zeichen bleiben je ein Token.
pub fn lexen(t: &str) -> Vec<Tok> {
    let mut out: Vec<Tok> = Vec::new();
    let mut i = 0;
    while let Some(c) = t[i..].chars().next() {
        let rest = &t[i..];
        if c.is_whitespace() {
            i += c.len_utf8();
            continue;
        }
        if rest.starts_with("//") {
            i += rest.find('\n').unwrap_or(rest.len());
            continue;
        }
        if rest.starts_with("/*") {
            i += block_kommentar(rest);
            continue;
        }
        let (art, len) = if let Some(len) = text_literal(rest) {
            (Art::Text, len)
        } else if c == '\'' || rest.starts_with("b'") {
            zeichen_oder_leben(rest)
        } else if c.is_alphabetic() || c == '_' {
            let roh = if rest.starts_with("r#") { 2 } else { 0 };
            (Art::Wort, roh + wort_laenge(&rest[roh..]))
        } else if c.is_ascii_digit() {
            // `t.0.1`: nach einem Punkt ist `0.1` kein Bruch, sondern zwei Feldzugriffe
            let nach_punkt = out.last().is_some_and(|v| &t[v.von..v.bis] == ".");
            (Art::Zahl, zahl_laenge(rest, nach_punkt))
        } else {
            (Art::Satz, MEHR.iter().find(|m| rest.starts_with(**m)).map_or(c.len_utf8(), |m| m.len()))
        };
        let len = len.max(1);
        out.push(Tok { art, von: i, bis: i + len });
        i += len;
    }
    out
}

fn block_kommentar(s: &str) -> usize {
    let (mut tiefe, mut i) = (0, 0);
    while i < s.len() {
        if s[i..].starts_with("/*") {
            tiefe += 1;
            i += 2;
        } else if s[i..].starts_with("*/") {
            tiefe -= 1;
            i += 2;
            if tiefe == 0 {
                return i;
            }
        } else {
            i += s[i..].chars().next().map_or(1, char::len_utf8);
        }
    }
    s.len()
}

/// Länge eines String-Literals am Anfang von `s`: `"…"`, `r#"…"#`, `b"…"`, `br"…"`, `c"…"`
fn text_literal(s: &str) -> Option<usize> {
    for p in ["br", "cr", "b", "c", "r", ""] {
        let Some(r) = s.strip_prefix(p) else { continue };
        if p.ends_with('r') {
            let rauten = r.len() - r.trim_start_matches('#').len();
            if !r[rauten..].starts_with('"') {
                continue;
            }
            let ende = format!("\"{}", "#".repeat(rauten));
            let start = p.len() + rauten + 1;
            return Some(s[start..].find(&ende).map_or(s.len(), |k| start + k + ende.len()));
        }
        if !r.starts_with('"') {
            continue;
        }
        let mut i = p.len() + 1;
        while let Some(c) = s[i..].chars().next() {
            i += c.len_utf8();
            if c == '\\' {
                i += s[i..].chars().next().map_or(0, char::len_utf8);
            } else if c == '"' {
                return Some(i);
            }
        }
        return Some(s.len());
    }
    None
}

/// `'x'`, `'\n'`, `b'x'` sind Zeichen, `'a` und `'static` Lebensdauern oder Sprungmarken
fn zeichen_oder_leben(s: &str) -> (Art, usize) {
    let p = if s.starts_with('b') { 2 } else { 1 };
    let r = &s[p..];
    if let Some(e) = r.strip_prefix('\\') {
        let erst = e.chars().next().map_or(0, char::len_utf8);
        return (Art::Zeichen, p + 1 + erst + e[erst..].find('\'').map_or(e.len() - erst, |k| k + 1));
    }
    let Some(c) = r.chars().next() else { return (Art::Satz, p) };
    if r[c.len_utf8()..].starts_with('\'') {
        return (Art::Zeichen, p + c.len_utf8() + 1);
    }
    (Art::Leben, p + wort_laenge(r))
}

fn wort_laenge(s: &str) -> usize {
    s.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(s.len())
}

fn zahl_laenge(s: &str, nach_punkt: bool) -> usize {
    let b = s.as_bytes();
    let basis = s.starts_with("0x") || s.starts_with("0b") || s.starts_with("0o");
    let (mut i, mut punkt) = (0, nach_punkt);
    while i < b.len() {
        let c = b[i];
        if !basis && (c == b'e' || c == b'E') && matches!(b.get(i + 1), Some(b'+' | b'-')) {
            i += 2;
        } else if c.is_ascii_alphanumeric() || c == b'_' {
            i += 1;
        } else if c == b'.' && !punkt && !basis && b.get(i + 1).is_some_and(u8::is_ascii_digit) {
            punkt = true;
            i += 1;
        } else {
            break;
        }
    }
    i
}

#[path = "umbenennen.rs"]
mod umbenennen;
pub use umbenennen::Plan;

/// Ein sicher bekannter Typ. `kopf`: was er ist (`Vec`, `HashMap`, `[]` für Slice/Array, `str`, `u8`,
/// `crate::Baum` für eigene Typen, `ext:…` für fremde Crates). `text`: wie er geschrieben steht.
#[derive(Clone, Debug, PartialEq)]
pub struct Typ {
    pub kopf: String,
    pub text: String,
    /// bei `Box<T>`, `Rc<T>`, `Arc<T>`: T, wenn sicher bekannt (Methoden gehen da durch)
    pub innen: Option<Box<Typ>>,
    /// generische Argumente, soweit sicher: `Vec<u8>` → [u8], `HashMap<K, V>` → [K, V], Tupel `(a, b)` → [a, b],
    /// `Iterator` → [Element]
    pub args: Vec<Option<Typ>>,
}

impl Typ {
    fn neu(kopf: &str, text: &str) -> Typ {
        Typ { kopf: kopf.to_owned(), text: text.to_owned(), innen: None, args: Vec::new() }
    }

    fn mit(kopf: &str, args: Vec<Option<Typ>>) -> Typ {
        Typ { args, ..Typ::neu(kopf, kopf) }
    }

    /// Generisches Argument `i`, wenn sicher bekannt
    pub fn arg(&self, i: usize) -> Option<Typ> {
        self.args.get(i).cloned().flatten()
    }

    /// Der Typ selbst und alles, wohin Methodenaufrufe durchgereicht werden: `Arc<Vec<u8>>` → Arc, Vec
    pub fn mit_deref(&self) -> Vec<&Typ> {
        let mut out = vec![self];
        while let Some(i) = out.last().and_then(|t| t.innen.as_deref()) {
            out.push(i);
        }
        out
    }

    /// Wie der Typ im Code hieße, ohne `&`: `Vec<u8>`, `Option<_>` (`_` = nicht sicher bekannt). None bei Modulen.
    pub fn anzeige(&self) -> Option<String> {
        let arg = |t: &Option<Typ>| t.as_ref().and_then(Typ::anzeige).unwrap_or_else(|| "_".into());
        let liste = |a: &[Option<Typ>]| a.iter().map(arg).collect::<Vec<_>>().join(", ");
        let k = self.kopf.as_str();
        Some(match k {
            "[]" => format!("[{}]", self.args.first().map_or("_".into(), arg)),
            "()" => format!("({})", liste(&self.args)),
            "Iterator" => format!("impl Iterator<Item = {}>", self.args.first().map_or("_".into(), arg)),
            "{ganz}" => "{Ganzzahl}".into(),
            "{komma}" => "{Kommazahl}".into(),
            _ if k.starts_with("std:") => return None,
            _ => {
                let name = k.strip_prefix("ext:").or_else(|| k.strip_prefix("crate::")).unwrap_or(k);
                let name = name.split('#').next().unwrap_or(name);
                if let Some(i) = &self.innen {
                    format!("{name}<{}>", i.anzeige()?)
                } else if self.args.is_empty() {
                    name.to_owned()
                } else {
                    format!("{name}<{}>", liste(&self.args))
                }
            }
        })
    }

    /// Ein Typ aus der Standardbibliothek oder ein eingebauter Typ
    pub fn aus_std(&self) -> bool {
        !self.kopf.contains(':')
    }
}

const PRIMITIV: [&str; 17] = ["bool", "char", "str", "u8", "u16", "u32", "u64", "u128", "usize", "i8", "i16", "i32", "i64", "i128", "isize", "f32", "f64"];
const PRELUDE: [&str; 5] = ["Vec", "String", "Box", "Option", "Result"];
/// Typen aus std, die unter ihrem Namen geführt werden (sonst `std:pfad`)
const STD_TYPEN: [&str; 27] = [
    "Vec", "String", "Box", "Option", "Result", "HashMap", "HashSet", "BTreeMap", "BTreeSet", "VecDeque", "LinkedList", "BinaryHeap", "Rc", "Arc", "RefCell", "Cell", "Mutex", "RwLock", "PathBuf", "Path", "OsString", "OsStr", "File", "Duration", "Instant", "Command", "Cow",
];
/// Sammlungen, die man mit `Typ::new()`, `with_capacity`, `from` oder `default` sicher bekommt
const KONSTRUIERBAR: [&str; 9] = ["Vec", "String", "HashMap", "HashSet", "BTreeMap", "BTreeSet", "VecDeque", "LinkedList", "BinaryHeap"];
/// Folgen, deren Element `args[0]` ist
const FOLGE: [&str; 7] = ["Vec", "[]", "VecDeque", "HashSet", "BTreeSet", "LinkedList", "BinaryHeap"];
const KARTE: [&str; 2] = ["HashMap", "BTreeMap"];
const GANZ: [&str; 13] = ["u8", "u16", "u32", "u64", "u128", "usize", "i8", "i16", "i32", "i64", "i128", "isize", "{ganz}"];
const KOMMA: [&str; 3] = ["f32", "f64", "{komma}"];

/// Ganzzahl (true), Kommazahl (false) oder keine Zahl
fn zahl_art(k: &str) -> Option<bool> {
    if GANZ.contains(&k) {
        Some(true)
    } else if KOMMA.contains(&k) {
        Some(false)
    } else {
        None
    }
}

/// Zwei Seiten, die gleich sein müssen (Rechnung, Bereich): die genauere, `{ganz}` gibt nach
fn genauer(a: Option<Typ>, b: Option<Typ>) -> Option<Typ> {
    match (a, b) {
        (Some(a), Some(b)) if a.kopf == b.kopf || b.kopf.starts_with('{') && zahl_art(&a.kopf) == zahl_art(&b.kopf) => Some(a),
        (Some(a), Some(b)) if a.kopf.starts_with('{') && zahl_art(&a.kopf) == zahl_art(&b.kopf) => Some(b),
        (Some(_), Some(_)) => None,
        (a, b) => a.or(b),
    }
}

/// Was beim Durchlaufen herauskommt (`for x in …`)
fn element(t: &Typ) -> Option<Typ> {
    let k = t.kopf.as_str();
    if k == "Iterator" || k == "Option" || k == "Result" || FOLGE.contains(&k) {
        t.arg(0)
    } else if KARTE.contains(&k) {
        Some(Typ::mit("()", vec![t.arg(0), t.arg(1)]))
    } else {
        None
    }
}

const SCHLUESSEL: [&str; 20] = ["mut", "ref", "box", "if", "in", "_", "true", "false", "let", "else", "match", "as", "move", "return", "where", "for", "while", "loop", "fn", "dyn"];

#[derive(Default)]
struct Datei {
    text: String,
    toks: Vec<Tok>,
    paar: Vec<usize>,
    importe: Vec<(String, String)>,
    globs: Vec<String>,
    /// eigene Typen dieser Datei, mit Anzahl (zweimal: per `cfg` o. ä., dann unklar)
    eigene: HashMap<String, usize>,
    fns: Vec<FnDef>,
    bloecke: Vec<Block>,
    /// Namen aus `mod name`
    module: Vec<String>,
    /// eigene Makros: (Name, enthält `let`)
    makros: Vec<(String, bool)>,
    /// `const`/`static` der Datei mit eindeutigem Namen und sicherem Typ
    konst: OnceLock<HashMap<String, Typ>>,
    /// erst beim ersten Blick in die Datei berechnet: in großen Projekten braucht man die wenigsten
    bind: OnceLock<(Vec<Bindung>, Vec<FnBereich>)>,
}

impl Datei {
    fn lesen(text: &str) -> Datei {
        let toks = lexen(text);
        let paar = paare(text, &toks);
        Datei { text: text.to_owned(), toks, paar, ..Datei::default() }
    }

    fn s(&self, k: usize) -> &str {
        self.toks.get(k).map_or("", |t| &self.text[t.von..t.bis])
    }

    fn wort(&self, k: usize) -> bool {
        self.toks.get(k).is_some_and(|t| t.art == Art::Wort)
    }

    /// Text der Tokens `von..bis`, Leerraum zusammengezogen
    fn text_von(&self, von: usize, bis: usize) -> String {
        if von >= bis {
            return String::new();
        }
        self.text[self.toks[von].von..self.toks[bis - 1].bis].split_whitespace().collect::<Vec<_>>().join(" ")
    }

    /// Erstes Token aus `ziele` ab `k` (bis ausschließlich `bis`) auf Klammertiefe 0, mit `<>` mitgezählt, wenn `spitz`
    fn finde(&self, mut k: usize, bis: usize, ziele: &[&str], spitz: bool) -> Option<usize> {
        let mut winkel = 0i32;
        while k < bis.min(self.toks.len()) {
            let s = self.s(k);
            if ziele.contains(&s) && winkel <= 0 {
                return Some(k);
            }
            match s {
                "(" | "[" | "{" => {
                    let p = self.paar[k];
                    if p == usize::MAX {
                        return None;
                    }
                    k = p;
                }
                "<" if spitz => winkel += 1,
                ">" if spitz => winkel -= 1,
                _ => {}
            }
            k += 1;
        }
        None
    }

    /// Hinter `<…>` ab `k` (das `<`): Index nach dem passenden `>`
    fn nach_generika(&self, mut k: usize) -> usize {
        let mut tiefe = 0;
        while k < self.toks.len() {
            match self.s(k) {
                "<" => tiefe += 1,
                ">" => {
                    tiefe -= 1;
                    if tiefe == 0 {
                        return k + 1;
                    }
                }
                "(" | "[" | "{" if self.paar[k] != usize::MAX => k = self.paar[k],
                ";" => return k,
                _ => {}
            }
            k += 1;
        }
        k
    }

    /// Anfang der Kette, die mit Token `j` endet: `self.a.b()?[0]` → Token von `self`
    fn anfang(&self, j: usize) -> Option<usize> {
        let mut k = j;
        loop {
            match self.s(k) {
                "?" if k > 0 => {
                    k -= 1;
                    continue;
                }
                ")" | "]" => {
                    let o = self.paar[k];
                    if o == usize::MAX {
                        return None;
                    }
                    // `(…)` als Anfang: Klammerausdruck oder Tupel
                    if self.s(o) == "(" && (o == 0 || !(self.wort(o - 1) || self.s(o - 1) == ">")) {
                        return (o == 0 || !matches!(self.s(o - 1), "." | "::")).then_some(o);
                    }
                    if o == 0 {
                        return None;
                    }
                    k = o - 1;
                    if self.s(o) == "[" {
                        if matches!(self.s(k), ")" | "]" | "?") {
                            continue;
                        }
                        if !self.wort(k) || SCHLUESSEL.contains(&self.s(k)) {
                            return None;
                        }
                    } else {
                        // Turbofish `name::<…>(`
                        if self.s(k) == ">" {
                            let mut tiefe = 0;
                            loop {
                                match self.s(k) {
                                    ">" => tiefe += 1,
                                    "<" => {
                                        tiefe -= 1;
                                        if tiefe == 0 {
                                            break;
                                        }
                                    }
                                    _ => {}
                                }
                                if k == 0 {
                                    return None;
                                }
                                k -= 1;
                            }
                            if k < 2 || self.s(k - 1) != "::" {
                                return None;
                            }
                            k -= 2;
                        }
                        if !self.wort(k) {
                            return None;
                        }
                    }
                }
                _ if self.wort(k) || self.toks[k].art == Art::Text => {}
                _ if self.toks[k].art == Art::Zahl && k > 0 && self.s(k - 1) == "." => {}
                _ => return None,
            }
            if k >= 2 && matches!(self.s(k - 1), "." | "::") {
                k -= 2;
                continue;
            }
            return Some(k);
        }
    }

    /// Namen der generischen Parameter in `<…>` ab `k`: `<'a, T: Clone, const N: usize>` → T, N
    fn generika(&self, k: usize) -> Vec<String> {
        if self.s(k) != "<" {
            return Vec::new();
        }
        let ende = self.nach_generika(k).saturating_sub(1);
        let mut out = Vec::new();
        let mut j = k + 1;
        while j < ende {
            if self.s(j) == "const" {
                j += 1;
            }
            if self.wort(j) {
                out.push(self.s(j).to_owned());
            }
            j = self.finde(j, ende, &[","], true).map_or(ende, |e| e + 1);
        }
        out
    }
}

#[derive(Clone, Debug)]
struct Bindung {
    name: String,
    typ: Option<Typ>,
    von: usize,
    bis: usize,
    /// wo der Name eingeführt wird (Bytes des Musters): für die Anzeige beim Drüberfahren
    muster: (usize, usize),
}

/// Eine Funktion in Bytes, mit den generischen Namen und `Self`, die darin gelten
#[derive(Clone, Debug)]
struct FnBereich {
    von: usize,
    bis: usize,
    gen: Vec<String>,
    selbst: Option<Typ>,
}

struct FnDef {
    datei: usize,
    name: String,
    /// Token des `fn`, Klammern der Parameter, Rumpf (falls da)
    fn_k: usize,
    param: (usize, usize),
    rumpf: Option<(usize, usize)>,
    ret: Option<(usize, usize)>,
    gen: Vec<String>,
    /// (Datei, Nummer in `Datei::bloecke`)
    block: Option<(usize, usize)>,
    lokal: bool,
}

/// `impl`- oder `trait`-Block: Tokens der Klammern, Typ von `Self`
struct Block {
    datei: usize,
    von: usize,
    bis: usize,
    selbst: Option<(usize, usize)>,
    gen: Vec<String>,
    trait_def: bool,
    /// `impl Trait for X`
    trait_impl: bool,
    selbst_typ: OnceLock<Option<Typ>>,
}

struct StructDef {
    datei: usize,
    gen: Vec<String>,
    felder: Vec<(String, usize, usize)>,
}

enum Variante {
    Leer,
    Tupel(Vec<(usize, usize)>),
    Felder(Vec<(String, usize, usize)>),
}

struct EnumDef {
    datei: usize,
    /// Token der `{`
    auf: usize,
    gen: Vec<String>,
    varianten: Vec<(String, Variante)>,
}

/// Das ganze Projekt verstanden: alle Dateien mit ihren Variablen und Typen.
/// Alles, was nach einem Namen sucht, geht über einen Index: sonst wächst die Zeit mit dem Quadrat der Projektgröße.
#[derive(Default)]
pub struct Projekt {
    dateien: Vec<Datei>,
    pfade: Vec<String>,
    nach_pfad: HashMap<String, usize>,
    nach_modul: HashMap<String, Vec<usize>>,
    defs: HashMap<String, usize>,
    structs: HashMap<String, Vec<StructDef>>,
    enums: HashMap<String, Vec<EnumDef>>,
    /// Name einer Funktion → (Datei, Nummer in `Datei::fns`)
    fn_index: HashMap<String, Vec<(usize, usize)>>,
    /// importierter Name → Dateien
    import_index: HashMap<String, Vec<usize>>,
    /// Wie oft es den Namen gibt: Enum-Varianten, `mod name`, eigene Makros, davon die mit `let`
    varianten: HashMap<String, usize>,
    module: HashMap<String, usize>,
    makros: HashMap<String, usize>,
    let_makros: HashMap<String, usize>,
    /// eigene Typen ohne Generika mit `#[derive(Copy)]`: (Datei, Name)
    copy: HashSet<(usize, String)>,
    /// `impl Copy for X`: Token-Bereich von X
    copy_impls: Vec<(usize, usize, usize)>,
}

fn plus(m: &mut HashMap<String, usize>, name: &str) {
    *m.entry(name.to_owned()).or_default() += 1;
}

fn minus(m: &mut HashMap<String, usize>, name: &str, n: usize) {
    if let Some(x) = m.get_mut(name) {
        *x -= n;
        if *x == 0 {
            m.remove(name);
        }
    }
}

impl Projekt {
    /// `texte`: (Pfad, Inhalt) aller .rs-Dateien
    pub fn neu(texte: &[(String, String)]) -> Projekt {
        let mut p = Projekt::default();
        let gelesen = crate::backend::parallel(texte, |(_, text)| Datei::lesen(text));
        for ((pfad, _), datei) in texte.iter().zip(gelesen) {
            p.anlegen(pfad, datei);
        }
        p
    }

    /// Neuer Inhalt für eine Datei; alle anderen bleiben gelesen. Eine unbekannte Datei kommt dazu.
    pub fn ersetzen(&mut self, pfad: &str, text: &str) {
        match self.datei(pfad) {
            Some(d) if self.dateien[d].text == text => return,
            Some(d) => {
                self.vergessen(d);
                self.dateien[d] = Datei::lesen(text);
                self.sammeln(d);
            }
            None => self.anlegen(pfad, Datei::lesen(text)),
        }
        // Typen können in jeder Datei vom geänderten Code abhängen
        for f in &mut self.dateien {
            f.konst.take();
            f.bind.take();
            for b in &mut f.bloecke {
                b.selbst_typ.take();
            }
        }
    }

    fn anlegen(&mut self, pfad: &str, datei: Datei) {
        let d = self.dateien.len();
        self.pfade.push(pfad.to_owned());
        self.nach_pfad.entry(pfad.to_owned()).or_insert(d);
        self.dateien.push(datei);
        if let Some(m) = self.modulpfad(d).map(|m| m.join("/")) {
            self.nach_modul.entry(m).or_default().push(d);
        }
        self.sammeln(d);
    }

    /// Gegenstück zu `sammeln`: nimmt alles aus den Listen, was aus Datei `d` kommt
    fn vergessen(&mut self, d: usize) {
        let f = std::mem::take(&mut self.dateien[d]);
        for (name, n) in &f.eigene {
            minus(&mut self.defs, name, *n);
            if let Some(v) = self.structs.get_mut(name) {
                v.retain(|x| x.datei != d);
            }
            if let Some(v) = self.enums.get_mut(name) {
                for (n, _) in v.iter().filter(|x| x.datei == d).flat_map(|x| &x.varianten) {
                    minus(&mut self.varianten, n, 1);
                }
                v.retain(|x| x.datei != d);
                if v.is_empty() {
                    self.enums.remove(name); // `contains_key` heißt: gibt es
                }
            }
        }
        for x in &f.fns {
            if let Some(v) = self.fn_index.get_mut(&x.name) {
                v.retain(|(e, _)| *e != d);
            }
        }
        for (n, _) in &f.importe {
            if let Some(v) = self.import_index.get_mut(n) {
                v.retain(|e| *e != d);
            }
        }
        for m in &f.module {
            minus(&mut self.module, m, 1);
        }
        for (m, hat_let) in &f.makros {
            minus(&mut self.makros, m, 1);
            if *hat_let {
                minus(&mut self.let_makros, m, 1);
            }
        }
        self.copy.retain(|(e, _)| *e != d);
        self.copy_impls.retain(|(e, _, _)| *e != d);
    }

    fn datei(&self, pfad: &str) -> Option<usize> {
        self.nach_pfad.get(pfad).copied()
    }

    /// Alle Funktionen, die `name` heißen
    fn fns_mit(&self, name: &str) -> impl Iterator<Item = &FnDef> {
        self.fn_index.get(name).into_iter().flatten().map(|&(d, i)| &self.dateien[d].fns[i])
    }

    fn block(&self, (d, i): (usize, usize)) -> &Block {
        &self.dateien[d].bloecke[i]
    }

    fn konst(&self, d: usize) -> &HashMap<String, Typ> {
        self.dateien[d].konst.get_or_init(|| self.konstanten(d))
    }

    /// Variablen und Funktionen der Datei `d`
    fn gebunden(&self, d: usize) -> &(Vec<Bindung>, Vec<FnBereich>) {
        self.dateien[d].bind.get_or_init(|| self.binden(d))
    }

    fn sicht(&self, d: usize) -> Sicht<'_> {
        let (bind, fns) = self.gebunden(d);
        Sicht { p: self, d, bind, fns, konst: self.konst(d) }
    }

    /// Typ der Variable `name`, wie sie an Stelle `byte` gilt
    pub fn typ_von(&self, pfad: &str, name: &str, byte: usize) -> Option<Typ> {
        let d = self.datei(pfad)?;
        let s = self.sicht(d);
        sicht_typ_von(s.bind, s.fns, s.konst, name, byte)
    }

    /// Typ des Ausdrucks, der direkt vor `byte` endet: `self.liste` in `self.liste.iter()`, wenn `byte` auf dem `.` steht
    pub fn typ_vor(&self, pfad: &str, byte: usize) -> Option<Typ> {
        let d = self.datei(pfad)?;
        let f = &self.dateien[d];
        let j = f.toks.iter().rposition(|t| t.bis <= byte)?;
        let k = f.anfang(j)?;
        let sicht = self.sicht(d);
        sicht.kette(k, j + 1)
    }

    /// Typ des Namens, über dem die Maus bei `byte` steht: Variable, Feld, Methoden- oder Funktionsaufruf (dann die Rückgabe)
    pub fn typ_am_wort(&self, pfad: &str, byte: usize) -> Option<Typ> {
        let d = self.datei(pfad)?;
        let f = &self.dateien[d];
        // `<=`: die Maus auf der rechten Hälfte des letzten Buchstabens landet schon hinter dem Wort
        let j = f.toks.iter().position(|t| t.von <= byte && byte <= t.bis && matches!(t.art, Art::Wort))?;
        let wort = f.s(j);
        if SCHLUESSEL.contains(&wort) || matches!(f.s(j + 1), "!" | "::") || wort.starts_with(|z: char| z.is_uppercase()) {
            return None;
        }
        // `name(…)` / `.name::<T>(…)`: Rückgabe des Aufrufs
        let mut ende = j;
        if f.s(ende + 1) == "::" && f.s(ende + 2) == "<" {
            ende = (ende + 3..f.toks.len()).find(|&x| f.s(x) == "(" && f.s(x - 1) == ">")? - 1;
        }
        if f.s(ende + 1) == "(" {
            ende = *f.paar.get(ende + 1).filter(|&&z| z != usize::MAX)?;
        }
        let k = f.anfang(ende)?;
        let sicht = self.sicht(d);
        // da, wo die Variable entsteht (`let x = …`, Parameter, `|x|`): die Bindung, deren Muster hier steht
        let b = f.toks[j].von;
        if let Some(bd) = sicht.bind.iter().find(|bd| bd.name == wort && bd.muster.0 <= b && b < bd.muster.1) {
            return bd.typ.clone();
        }
        sicht.kette(k, ende + 1)
    }

    /// Woher der erste Name eines Pfads kommt, wie er in `pfad` geschrieben steht: `Some("tokio")` für fremde Crates und std,
    /// `Some("crate")` für eigenen Code, None: nicht sicher
    fn herkunft(&self, d: usize, erst: &str) -> Option<String> {
        let f = &self.dateien[d];
        if matches!(erst, "crate" | "self" | "super" | "Self") {
            return Some("crate".into());
        }
        let importe: HashSet<&str> = f.importe.iter().filter(|(n, _)| n == erst).map(|(_, p)| p.as_str()).collect();
        if importe.len() > 1 {
            return None;
        }
        let eigen = self.defs.contains_key(erst) || self.module.contains_key(erst) || self.fns_mit(erst).any(|x| x.block.is_none());
        if let Some(p) = importe.into_iter().next() {
            let anfang = p.split("::").next().unwrap_or("");
            return Some(if self.intern_anfang(p) { "crate".into() } else { anfang.to_owned() });
        }
        if eigen {
            return Some("crate".into());
        }
        // `use serenity::prelude::*`: nur wenn alle fremden Globs aus derselben Crate kommen
        let globs: HashSet<&str> = f.globs.iter().filter(|g| !self.intern_anfang(g)).filter_map(|g| g.split("::").next()).collect();
        match globs.len() {
            0 => Some(erst.to_owned()), // Name einer Crate, oder etwas aus dem Prelude
            1 => globs.into_iter().next().map(str::to_owned),
            _ => None,
        }
    }

    /// Kommt der erste Name eines Pfads (`time` in `time::sleep`) aus einer dieser Crates?
    pub fn aus_crate(&self, pfad: &str, erst: &str, crates: &[&str]) -> bool {
        self.datei(pfad).and_then(|d| self.herkunft(d, erst)).is_some_and(|h| crates.contains(&h.as_str()))
    }

    /// Ist der erste Name eines Pfads sicher etwas anderes als std (eigener Code oder eine fremde Crate)?
    pub fn nicht_std(&self, pfad: &str, erst: &str) -> bool {
        let Some(d) = self.datei(pfad) else { return false };
        match self.herkunft(d, erst) {
            Some(h) => h != erst && !matches!(h.as_str(), "std" | "core" | "alloc"),
            None => true,
        }
    }

    /// Crates, die in dieser Datei vorkommen: importiert oder als `crate::…` geschrieben
    pub fn nutzt_crate(&self, pfad: &str, name: &str) -> bool {
        let Some(d) = self.datei(pfad) else { return false };
        let f = &self.dateien[d];
        (0..f.toks.len()).any(|k| f.s(k) == name && f.s(k + 1) == "::" && (k == 0 || f.s(k - 1) != "::"))
    }

    /// Gibt es im Projekt irgendeine Funktion oder Methode, die so heißt?
    pub fn hat_fn(&self, name: &str) -> bool {
        self.fns_mit(name).next().is_some()
    }

    /// Methoden (mit `self`) und Felder eines eigenen Typs, für die Vorschläge beim Tippen: (Name, ist Methode)
    pub fn eigene_namen(&self, typ: &Typ) -> Vec<(String, bool)> {
        let Some((name, datei)) = self.eigen_name(typ) else { return Vec::new() };
        let mut out: Vec<(String, bool)> = Vec::new();
        for x in self.dateien.iter().flat_map(|f| &f.fns) {
            let hat_self = (x.param.0 + 1..x.param.1).take(4).any(|k| self.dateien[x.datei].s(k) == "self");
            if hat_self && !x.lokal && x.block.and_then(|b| self.block_selbst(b)).is_some_and(|t| t.kopf == typ.kopf) {
                out.push((x.name.clone(), true));
            }
        }
        for sd in self.structs.get(name).into_iter().flatten().filter(|sd| datei.is_none_or(|d| d == sd.datei)) {
            out.extend(sd.felder.iter().filter(|(n, _, _)| !n.starts_with(|z: char| z.is_ascii_digit())).map(|(n, _, _)| (n.clone(), false)));
        }
        out.sort();
        out.dedup();
        out
    }

    // ---------- Sammeln: Importe, Typen, Funktionen, Blöcke ----------

    fn sammeln(&mut self, d: usize) {
        let f = &self.dateien[d];
        let n = f.toks.len();
        let (mut importe, mut globs, mut eigene) = (Vec::new(), Vec::new(), HashMap::<String, usize>::new());
        let mut defs: Vec<String> = Vec::new();
        let mut structs: Vec<(String, StructDef)> = Vec::new();
        let mut enums: Vec<(String, EnumDef)> = Vec::new();
        let mut module: Vec<String> = Vec::new();
        let mut copy: Vec<String> = Vec::new();
        let mut copy_impls: Vec<(usize, usize, usize)> = Vec::new();
        let mut makros: Vec<(String, bool)> = Vec::new();
        let mut bloecke: Vec<Block> = Vec::new();
        let mut fns: Vec<FnDef> = Vec::new();
        let mut k = 0;
        while k < n {
            let s = f.s(k);
            let vorher = if k == 0 { "" } else { f.s(k - 1) };
            match s {
                "use" if !matches!(vorher, "." | "::") => {
                    let mut j = k + 1;
                    use_baum(f, &mut j, "", &mut importe, &mut globs);
                }
                "struct" | "enum" | "union" | "trait" | "type" if f.wort(k + 1) => {
                    let name = f.s(k + 1).to_owned();
                    defs.push(name.clone());
                    *eigene.entry(name.clone()).or_default() += 1;
                    if s == "struct" {
                        if let Some(sd) = struct_felder(f, d, k + 2) {
                            structs.push((name.clone(), sd));
                        }
                    }
                    if s == "enum" {
                        if let Some(ed) = enum_varianten(f, d, k + 2) {
                            enums.push((name.clone(), ed));
                        }
                    }
                    if matches!(s, "struct" | "enum") && f.s(k + 2) != "<" && hat_derive_copy(f, k) {
                        copy.push(name);
                    }
                    if s == "trait" {
                        if let Some(o) = f.finde(k + 2, n, &["{", ";"], true).filter(|&o| f.s(o) == "{") {
                            bloecke.push(Block { datei: d, von: o, bis: f.paar[o], selbst: None, gen: f.generika(k + 2), trait_def: true, trait_impl: false, selbst_typ: OnceLock::new() });
                        }
                    }
                }
                "mod" if f.wort(k + 1) && matches!(f.s(k + 2), ";" | "{") => {
                    module.push(f.s(k + 1).to_owned());
                }
                "macro_rules" if f.s(k + 1) == "!" && f.wort(k + 2) => {
                    let o = k + 3;
                    let hat_let = f.paar.get(o).is_some_and(|&e| e != usize::MAX && (o..e).any(|j| f.s(j) == "let"));
                    makros.push((f.s(k + 2).to_owned(), hat_let));
                }
                "impl" if k == 0 || matches!(vorher, "}" | ";" | "]" | "{" | "unsafe" | "default") => {
                    let gen = f.generika(k + 1);
                    let start = if f.s(k + 1) == "<" { f.nach_generika(k + 1) } else { k + 1 };
                    if let Some(o) = f.finde(start, n, &["{", ";"], true).filter(|&o| f.s(o) == "{") {
                        let ende = f.finde(start, o, &["where"], true).unwrap_or(o);
                        let typ_start = f.finde(start, ende, &["for"], true).map_or(start, |x| x + 1);
                        // `impl Copy for X {}` (ohne Generika am impl)
                        if f.s(start) == "Copy" && typ_start == start + 2 && f.s(k + 1) != "<" {
                            copy_impls.push((d, typ_start, ende));
                        }
                        bloecke.push(Block { datei: d, von: o, bis: f.paar[o], selbst: Some((typ_start, ende)), gen, trait_def: false, trait_impl: typ_start != start, selbst_typ: OnceLock::new() });
                    }
                }
                "fn" if f.wort(k + 1) => {
                    if let Some(def) = fn_def(f, d, k) {
                        fns.push(def);
                    }
                }
                _ => {}
            }
            k += 1;
        }
        for fd in &mut fns {
            fd.block = bloecke.iter().enumerate().filter(|(_, b)| b.von < fd.fn_k && fd.fn_k < b.bis).max_by_key(|(_, b)| b.von).map(|(i, _)| (d, i));
        }
        // eine Funktion in einem anderen Funktionsrumpf ist lokal und zählt nicht als Projekt-Funktion.
        // `fns` steht in der Reihenfolge im Text: das bisher weiteste Rumpfende reicht zum Vergleichen.
        let mut weitestes = 0;
        for fd in &mut fns {
            fd.lokal = fd.fn_k < weitestes;
            weitestes = weitestes.max(fd.rumpf.map_or(0, |r| r.1));
        }
        for (i, fd) in fns.iter().enumerate() {
            self.fn_index.entry(fd.name.clone()).or_default().push((d, i));
        }
        for name in defs {
            plus(&mut self.defs, &name);
        }
        for (name, sd) in structs {
            self.structs.entry(name).or_default().push(sd);
        }
        for (name, ed) in enums {
            for (n, _) in &ed.varianten {
                plus(&mut self.varianten, n);
            }
            self.enums.entry(name).or_default().push(ed);
        }
        for m in &module {
            plus(&mut self.module, m);
        }
        for (m, hat_let) in &makros {
            plus(&mut self.makros, m);
            if *hat_let {
                plus(&mut self.let_makros, m);
            }
        }
        for (n, _) in &importe {
            self.import_index.entry(n.clone()).or_default().push(d);
        }
        self.copy.extend(copy.into_iter().map(|n| (d, n)));
        self.copy_impls.extend(copy_impls);
        let f = &mut self.dateien[d];
        f.importe = importe;
        f.globs = globs;
        f.eigene = eigene;
        f.fns = fns;
        f.bloecke = bloecke;
        f.module = module;
        f.makros = makros;
    }

    // ---------- Typen auflösen ----------

    /// Kopf eines einzelnen Typnamens, wie er in Datei `d` gemeint ist
    fn kopf_von_name(&self, d: usize, x: &str) -> Option<String> {
        let f = &self.dateien[d];
        let pfade: HashSet<&str> = f.importe.iter().filter(|(n, _)| n == x).map(|(_, p)| p.as_str()).collect();
        if pfade.len() > 1 {
            return None;
        }
        if let Some(p) = pfade.into_iter().next() {
            // importiert und hier definiert: je nach `cfg` das eine oder das andere
            if f.eigene.contains_key(x) {
                return None;
            }
            let seg: Vec<&str> = p.split("::").collect();
            if seg.len() < 2 || seg[0] == x {
                return None;
            }
            return self.kopf_von_pfad(d, &seg);
        }
        let eigen = self.defs.get(x).copied().unwrap_or(0);
        if PRIMITIV.contains(&x) && eigen == 0 {
            return Some(x.to_owned());
        }
        // `use fremde_crate::*` kann jeden Namen verdecken
        if f.globs.iter().any(|g| !matches!(g.split("::").next(), Some("std" | "core" | "alloc")) && !self.intern_anfang(g)) {
            return None;
        }
        // in dieser Datei definiert: der gilt hier (verdeckt Importe per Glob und das Prelude)
        if let Some(&n) = f.eigene.get(x) {
            return (n == 1).then(|| self.eigen_kopf(d, x));
        }
        if eigen > 0 {
            // woanders im Projekt definiert: nur eindeutig, und nur über einen eigenen Glob (`use super::*`) hereingeholt.
            // Ein std-Glob könnte einen gleichnamigen bringen.
            let sichtbar = !f.globs.is_empty() && f.globs.iter().all(|g| self.intern_anfang(g));
            return (eigen == 1 && sichtbar && !self.irgendwo_importiert(x) && !PRELUDE.contains(&x)).then(|| format!("crate::{x}"));
        }
        if PRELUDE.contains(&x) {
            return Some(x.to_owned());
        }
        // nicht importiert, nicht definiert: kann nur über `use super::*` & Co. kommen
        if f.globs.is_empty() {
            return None;
        }
        self.projekt_typ(x)
    }

    /// Wird `x` irgendwo von außerhalb importiert (oder umbenannt)? Dann kann `x` auch etwas anderes als der eigene Typ sein.
    fn irgendwo_importiert(&self, x: &str) -> bool {
        self.import_index.get(x).into_iter().flatten().any(|&d| self.dateien[d].importe.iter().any(|(n, p)| n == x && !self.intern(p, x)))
    }

    /// Pfad, der im eigenen Crate anfängt: `crate::…`, `self::…`, `super::…`, ein eigenes Modul oder ein eigener Typ (`Enum::*`)
    fn intern_anfang(&self, pfad: &str) -> bool {
        let erst = pfad.split("::").next().unwrap_or("");
        matches!(erst, "crate" | "self" | "super") || self.module.contains_key(erst) || self.defs.contains_key(erst)
    }

    /// Import aus dem eigenen Crate, ohne Umbenennung: `use crate::a::X`, `use super::X`, `use a::X` (eigenes Modul a)
    fn intern(&self, pfad: &str, name: &str) -> bool {
        self.intern_anfang(pfad) && pfad.rsplit("::").next() == Some(name)
    }

    /// Kopf des in Datei `d` definierten Typs `x`: `crate::x`, bei gleichen Namen in mehreren Dateien `crate::x#d`
    fn eigen_kopf(&self, d: usize, x: &str) -> String {
        if self.defs.get(x).copied().unwrap_or(0) == 1 { format!("crate::{x}") } else { format!("crate::{x}#{d}") }
    }

    /// Name und (bei gleichen Namen) Datei eines eigenen Typs
    fn eigen_name<'a>(&self, typ: &'a Typ) -> Option<(&'a str, Option<usize>)> {
        let rest = typ.kopf.strip_prefix("crate::")?;
        Some(match rest.split_once('#') {
            Some((n, d)) => (n, Some(d.parse().ok()?)),
            None => (rest, None),
        })
    }

    /// Modulpfad einer Datei: `src/a/b.rs` → [a, b], `src/a/mod.rs` → [a], `src/lib.rs` → []
    fn modulpfad(&self, d: usize) -> Option<Vec<&str>> {
        let p = &self.pfade[d];
        let rest = &p[p.rfind("src/")? + 4..];
        let rest = rest.strip_suffix(".rs")?;
        let mut teile: Vec<&str> = rest.split('/').collect();
        if matches!(teile.last(), Some(&"mod")) || teile.len() == 1 && matches!(teile[0], "lib" | "main") {
            teile.pop();
        }
        Some(teile)
    }

    /// Datei, in der der Typ hinter dem Pfad `seg` (ab Datei `d` gesehen) steht, wenn sie eindeutig ist
    fn datei_von_pfad(&self, d: usize, seg: &[&str]) -> Option<usize> {
        let mut modul: Vec<&str> = match seg[0] {
            "crate" => Vec::new(),
            "self" => self.modulpfad(d)?,
            "super" => {
                let mut m = self.modulpfad(d)?;
                m.pop()?;
                m
            }
            erst => {
                let mut m = self.modulpfad(d)?;
                m.push(erst);
                m
            }
        };
        let mut i = 1;
        while i + 1 < seg.len() && seg[i] == "super" {
            modul.pop()?;
            i += 1;
        }
        modul.extend_from_slice(&seg[i..seg.len() - 1]);
        match self.nach_modul.get(&modul.join("/")).map(Vec::as_slice) {
            Some([x]) => Some(*x),
            _ => None,
        }
    }

    /// Eigener Typ über einen Pfad: erst die Datei, auf die der Pfad zeigt, sonst projektweit eindeutig
    fn eigen_ueber_pfad(&self, d: usize, seg: &[&str]) -> Option<String> {
        let letzt = *seg.last()?;
        if let Some(dd) = self.datei_von_pfad(d, seg) {
            if self.dateien[dd].eigene.get(letzt) == Some(&1) {
                return Some(self.eigen_kopf(dd, letzt));
            }
        }
        self.projekt_typ(letzt)
    }

    /// `x`, wie er im ganzen Projekt gemeint ist (`crate::x`, oder über überall gleiche std-Importe)
    fn projekt_typ(&self, x: &str) -> Option<String> {
        let eigen = self.defs.get(x).copied().unwrap_or(0);
        if eigen == 1 && !self.irgendwo_importiert(x) {
            return Some(format!("crate::{x}"));
        }
        if eigen > 0 {
            return None;
        }
        let mut koepfe = HashSet::new();
        for &d in self.import_index.get(x).into_iter().flatten() {
            for (n, p) in &self.dateien[d].importe {
                if n == x {
                    let seg: Vec<&str> = p.split("::").collect();
                    if !matches!(seg[0], "std" | "core" | "alloc") {
                        return None;
                    }
                    koepfe.insert(self.kopf_von_pfad(d, &seg));
                }
            }
        }
        if koepfe.len() == 1 { koepfe.into_iter().next().flatten() } else { None }
    }

    fn kopf_von_pfad(&self, d: usize, seg: &[&str]) -> Option<String> {
        let letzt = *seg.last()?;
        match seg[0] {
            "std" | "core" | "alloc" => {
                if STD_TYPEN.contains(&letzt) || PRIMITIV.contains(&letzt) {
                    Some(letzt.to_owned())
                } else if letzt.starts_with("Atomic") && seg.contains(&"atomic") {
                    Some("Atomic".to_owned())
                } else {
                    Some(format!("std:{}", seg.join("::")))
                }
            }
            "crate" | "self" | "super" => self.eigen_ueber_pfad(d, seg),
            erst => {
                let f = &self.dateien[d];
                let pfade: Vec<&str> = f.importe.iter().filter(|(n, _)| n == erst).map(|(_, p)| p.as_str()).collect();
                match pfade.as_slice() {
                    [p] if !p.starts_with(&format!("{erst}::")) && *p != erst => {
                        let mut voll: Vec<&str> = p.split("::").collect();
                        voll.extend_from_slice(&seg[1..]);
                        self.kopf_von_pfad(d, &voll)
                    }
                    // eigenes Modul (`mod a;`): `a::X` ist der eigene Typ, wenn keine Crate so heißt
                [] if self.module.contains_key(erst) && !self.irgendwo_importiert(erst) => self.eigen_ueber_pfad(d, seg),
                [] | [_] => Some(format!("ext:{}", seg.join("::"))),
                    _ => None,
                }
            }
        }
    }

    /// Typ aus den Tokens `k..bis` von Datei `d`
    fn typ_aus(&self, d: usize, mut k: usize, bis: usize, gen: &[String], selbst: Option<&Typ>) -> Option<Typ> {
        let f = &self.dateien[d];
        while k < bis && (matches!(f.s(k), "&" | "&&" | "mut") || f.toks[k].art == Art::Leben) {
            k += 1;
        }
        if k >= bis {
            return None;
        }
        let text = f.text_von(k, bis);
        match f.s(k) {
            // `[T]`, `[T; N]`
            "[" if f.paar[k] == bis - 1 => {
                let ende = f.finde(k + 1, bis - 1, &[";"], true).unwrap_or(bis - 1);
                return Some(Typ { kopf: "[]".into(), text, innen: None, args: vec![self.typ_aus(d, k + 1, ende, gen, selbst)] });
            }
            "(" if f.paar[k] == bis - 1 => {
                let args = teile(f, k + 1, bis - 1).into_iter().map(|(a, b)| self.typ_aus(d, a, b, gen, selbst)).collect();
                return Some(Typ { kopf: "()".into(), text, innen: None, args });
            }
            "Self" if k + 1 == bis => return selbst.cloned(),
            // `impl Iterator<Item = T>`: sicher ein Iterator, und sonst nichts
            "impl" if matches!(f.s(k + 1), "Iterator" | "DoubleEndedIterator" | "ExactSizeIterator")
                && !self.defs.contains_key(f.s(k + 1))
                && f.s(k + 2) == "<"
                && f.nach_generika(k + 2) == bis
                && f.s(k + 3) == "Item"
                && f.s(k + 4) == "=" =>
            {
                return Some(Typ::mit("Iterator", vec![self.typ_aus(d, k + 5, bis - 1, gen, selbst)]));
            }
            _ => {}
        }
        if f.s(k) == "::" {
            k += 1;
        }
        let mut seg: Vec<&str> = Vec::new();
        let mut generika;
        loop {
            if !f.wort(k) || matches!(f.s(k), "dyn" | "impl" | "fn" | "_" | "Self" | "unsafe" | "extern") {
                return None;
            }
            seg.push(f.s(k));
            k += 1;
            generika = None;
            if f.s(k) == "<" && k < bis {
                let nach = f.nach_generika(k);
                generika = Some((k + 1, nach - 1));
                k = nach;
            }
            if k < bis && f.s(k) == "::" {
                k += 1;
                continue;
            }
            break;
        }
        if k != bis {
            return None;
        }
        let kopf = if seg.len() == 1 {
            if gen.iter().any(|g| g == seg[0]) {
                return None;
            }
            self.kopf_von_name(d, seg[0])?
        } else {
            self.kopf_von_pfad(d, &seg)?
        };
        let args: Vec<Option<Typ>> = generika.map_or_else(Vec::new, |(a, b)| {
            teile(f, a, b).into_iter().filter(|&(x, y)| !(y == x + 1 && f.toks[x].art == Art::Leben)).map(|(x, y)| self.typ_aus(d, x, y, gen, selbst)).collect()
        });
        // `Box<T>`, `Rc<T>`, `Arc<T>`: Methoden gehen zu T durch
        let innen = (matches!(kopf.as_str(), "Box" | "Rc" | "Arc") && args.len() == 1).then(|| args[0].clone()).flatten().map(Box::new);
        Some(Typ { kopf, text, innen, args })
    }

    /// Ist der eigene Typ sicher `Copy` (`#[derive(Copy)]` ohne Generika, oder `impl Copy for X`)?
    pub fn ist_copy(&self, typ: &Typ) -> bool {
        let Some((name, datei)) = self.eigen_name(typ) else { return false };
        let derive = self.copy.iter().any(|(d, n)| n == name && datei.is_none_or(|x| x == *d));
        derive || self.copy_impls.iter().any(|&(d, a, b)| self.typ_aus(d, a, b, &[], None).is_some_and(|t| t.kopf == typ.kopf))
    }

    /// Hat der eigene Typ (`crate::X`) genau eine Methode `name` im Projekt?
    pub fn hat_methode(&self, typ: &Typ, name: &str) -> bool {
        typ.kopf.starts_with("crate::") && self.eigene_methode(typ, name).is_some()
    }

    /// `Self` eines Blocks
    fn block_selbst(&self, b: (usize, usize)) -> Option<Typ> {
        let bl = self.block(b);
        bl.selbst_typ.get_or_init(|| bl.selbst.and_then(|(von, bis)| self.typ_aus(bl.datei, von, bis, &bl.gen, None))).clone()
    }

    /// Rückgabetyp einer Funktion
    fn rueckgabe(&self, fd: &FnDef) -> Option<Typ> {
        let (von, bis) = fd.ret?;
        let mut gen = fd.gen.clone();
        let mut selbst = None;
        if let Some(b) = fd.block {
            gen.extend(self.block(b).gen.iter().cloned());
            selbst = self.block_selbst(b);
        }
        self.typ_aus(fd.datei, von, bis, &gen, selbst.as_ref())
    }

    /// Freie Funktion `name` im Projekt, wenn eindeutig und nicht von außen importiert
    fn freie_fn(&self, d: usize, name: &str) -> Option<Typ> {
        if self.dateien[d].importe.iter().any(|(n, p)| n == name && !self.intern(p, name)) {
            return None;
        }
        let alle: Vec<&FnDef> = self.fns_mit(name).filter(|f| f.block.is_none() || f.lokal).collect();
        match alle.as_slice() {
            [f] if !f.lokal => self.rueckgabe(f),
            _ => None,
        }
    }

    /// Methode oder zugehörige Funktion `name` eines eigenen Typs (`crate::X`)
    fn eigene_methode(&self, typ: &Typ, name: &str) -> Option<Typ> {
        let passend: Vec<&FnDef> = self
            .fns_mit(name)
            .filter(|f| !f.lokal)
            .filter(|f| f.block.is_some_and(|b| !self.block(b).trait_def && self.block_selbst(b).is_some_and(|s| s.kopf == typ.kopf)))
            .collect();
        match passend.as_slice() {
            [f] => self.rueckgabe(f),
            _ => None,
        }
    }

    /// Feld `name` eines eigenen Structs
    fn feld(&self, typ: &Typ, name: &str) -> Option<Typ> {
        let (s, datei) = self.eigen_name(typ)?;
        let alle: Vec<&StructDef> = self.structs.get(s)?.iter().filter(|sd| datei.is_none_or(|d| sd.datei == d)).collect();
        let [sd] = alle.as_slice() else { return None };
        // zweimal derselbe Name: Felder mit `#[cfg]`
        let [(_, von, bis)] = sd.felder.iter().filter(|(n, _, _)| n == name).collect::<Vec<_>>()[..] else { return None };
        self.typ_aus(sd.datei, *von, *bis, &sd.gen, None)
    }

    /// Variante `name` des eigenen Enums `typ`
    fn variante(&self, typ: &Typ, name: &str) -> Option<(&EnumDef, &Variante)> {
        let (e, datei) = self.eigen_name(typ)?;
        let alle: Vec<&EnumDef> = self.enums.get(e)?.iter().filter(|ed| datei.is_none_or(|d| ed.datei == d)).collect();
        let [ed] = alle.as_slice() else { return None };
        ed.varianten.iter().find(|(n, _)| n == name).map(|(_, v)| (*ed, v))
    }

    /// Gibt es irgendwo eine Variante oder Funktion, die so heißt? Dann ist `Some(…)` & Co. nicht sicher das aus std.
    fn verdeckt(&self, name: &str) -> bool {
        self.hat_fn(name) || self.varianten.contains_key(name) || self.defs.contains_key(name)
    }

    // ---------- Muster: welcher Name bekommt welchen Typ ----------

    /// Namen im Muster `von..bis` mit ihrem Typ, wenn der Wert den Typ `typ` hat. Was unklar ist, bekommt None.
    #[allow(clippy::too_many_arguments)]
    fn muster(&self, d: usize, von: usize, bis: usize, typ: Option<&Typ>, gen: &[String], selbst: Option<&Typ>, out: &mut Vec<(String, Option<Typ>)>) {
        let f = &self.dateien[d];
        let unklar = |out: &mut Vec<(String, Option<Typ>)>| out.extend(muster_namen(f, von, bis).into_iter().map(|n| (n, None)));
        let mut a = von;
        while a < bis && matches!(f.s(a), "&" | "&&") {
            a += 1;
            if f.s(a) == "mut" {
                a += 1;
            }
        }
        if a >= bis || f.finde(a, bis, &["|", "@", "..", "..="], false).is_some() {
            return unklar(out);
        }
        if let Some(x) = einzelner_name(f, a, bis) {
            out.push((f.s(x).to_owned(), typ.cloned()));
            return;
        }
        if f.s(a) == "(" && f.paar[a] == bis - 1 {
            let t = teile(f, a + 1, bis - 1);
            match typ.filter(|ty| ty.kopf == "()" && ty.args.len() == t.len()) {
                Some(ty) => {
                    for (i, (x, y)) in t.into_iter().enumerate() {
                        self.muster(d, x, y, ty.arg(i).as_ref(), gen, selbst, out);
                    }
                }
                None => unklar(out),
            }
            return;
        }
        // Pfad, dann `(…)` oder `{…}`
        let mut j = a;
        while f.wort(j) && f.s(j + 1) == "::" && f.wort(j + 2) {
            j += 2;
        }
        let o = j + 1;
        if !(f.wort(j) && matches!(f.s(o), "(" | "{") && f.paar[o] == bis - 1) {
            return unklar(out);
        }
        let name = f.s(j);
        // Typ des Pfads vor der Variante: `E` in `E::A`, `Self` in `Self::A`
        let enum_typ = || if j == a { None } else if j == a + 2 && f.s(a) == "Self" { selbst.cloned() } else { self.typ_aus(d, a, j - 1, gen, selbst) };
        if f.s(o) == "(" {
            let typen: Option<Vec<Option<Typ>>> = if j == a {
                match (name, typ.map(|t| t.kopf.as_str())) {
                    ("Some", Some("Option")) | ("Ok", Some("Result")) => Some(vec![typ.and_then(|t| t.arg(0))]),
                    ("Err", Some("Result")) => Some(vec![typ.and_then(|t| t.arg(1))]),
                    _ => None,
                }
            } else {
                enum_typ().and_then(|et| match self.variante(&et, name) {
                    Some((ed, Variante::Tupel(fs))) => Some(fs.iter().map(|&(x, y)| self.typ_aus(ed.datei, x, y, &ed.gen, Some(&et))).collect()),
                    _ => None,
                })
            };
            let t = teile(f, o + 1, bis - 1);
            match typen {
                Some(ts) if ts.len() == t.len() => {
                    for ((x, y), ty) in t.into_iter().zip(ts) {
                        self.muster(d, x, y, ty.as_ref(), gen, selbst, out);
                    }
                }
                _ => unklar(out),
            }
            return;
        }
        // `{ feld, feld: muster, .. }`: Enum-Variante oder Struct
        let feld_typ: FeldTyp<'_> = match enum_typ().and_then(|et| self.variante(&et, name).map(|v| (et.clone(), v))) {
            Some((et, (ed, Variante::Felder(fs)))) => {
                Box::new(move |n: &str| fs.iter().find(|(m, _, _)| m == n).and_then(|&(_, x, y)| self.typ_aus(ed.datei, x, y, &ed.gen, Some(&et))))
            }
            Some(_) => return unklar(out),
            None => match self.typ_aus(d, a, j + 1, gen, selbst) {
                Some(st) if st.kopf.starts_with("crate::") => Box::new(move |n: &str| self.feld(&st, n)),
                _ => return unklar(out),
            },
        };
        for (x, y) in teile(f, o + 1, bis - 1) {
            if f.s(x) == ".." {
                continue;
            }
            match f.finde(x, y, &[":"], true) {
                Some(c) if c == x + 1 => self.muster(d, c + 1, y, feld_typ(f.s(x)).as_ref(), gen, selbst, out),
                Some(_) => out.extend(muster_namen(f, x, y).into_iter().map(|n| (n, None))),
                None => match einzelner_name(f, x, y) {
                    Some(n) => out.push((f.s(n).to_owned(), feld_typ(f.s(n)))),
                    None => out.extend(muster_namen(f, x, y).into_iter().map(|n| (n, None))),
                },
            }
        }
    }

    /// Bindungen für ein Muster anlegen. Jeder Name, den das Muster vielleicht bindet, verdeckt (notfalls mit None).
    #[allow(clippy::too_many_arguments)]
    fn binde_muster(&self, d: usize, von: usize, bis: usize, typ: Option<&Typ>, gen: &[String], selbst: Option<&Typ>, b: (usize, usize), neu: &mut Vec<Bindung>) {
        let mut out = Vec::new();
        self.muster(d, von, bis, typ, gen, selbst, &mut out);
        for n in muster_namen(&self.dateien[d], von, bis) {
            if !out.iter().any(|(m, _)| *m == n) {
                out.push((n, None));
            }
        }
        let f = &self.dateien[d];
        let muster = (f.toks.get(von).map_or(0, |t| t.von), f.toks.get(bis.saturating_sub(1)).map_or(0, |t| t.bis));
        neu.extend(out.into_iter().map(|(name, typ)| Bindung { name, typ, von: b.0, bis: b.1, muster }));
    }

    // ---------- Bindungen: welche Variable gilt wo ----------

    /// `const N: T` und `static N: T` der Datei. Kommt ein Name doppelt vor oder steht er in einem `impl`, zählt er nicht.
    fn konstanten(&self, d: usize) -> HashMap<String, Typ> {
        let f = &self.dateien[d];
        let mut gesehen: HashMap<String, Option<(usize, usize)>> = HashMap::new();
        for k in 0..f.toks.len() {
            if !matches!(f.s(k), "const" | "static") || f.s(k + 1) == "fn" {
                continue;
            }
            let n = if f.s(k + 1) == "mut" { k + 2 } else { k + 1 };
            if !f.wort(n) || f.s(n + 1) != ":" || f.s(n) == "_" {
                continue;
            }
            let im_block = f.bloecke.iter().any(|b| b.von < k && k < b.bis);
            let ende = f.finde(n + 2, f.toks.len(), &["=", ";"], true).unwrap_or(n + 2);
            let e = gesehen.entry(f.s(n).to_owned()).or_insert(Some((n + 2, ende)));
            if im_block || e.is_some_and(|x| x != (n + 2, ende)) {
                *e = None;
            }
        }
        gesehen.into_iter().filter_map(|(name, r)| r.and_then(|(a, b)| self.typ_aus(d, a, b, &[], None)).map(|t| (name, t))).collect()
    }

    fn binden(&self, d: usize) -> (Vec<Bindung>, Vec<FnBereich>) {
        let mut bind: Vec<Bindung> = Vec::new();
        let mut bereiche: Vec<FnBereich> = Vec::new();
        let f = &self.dateien[d];
        let mut defs: Vec<&FnDef> = f.fns.iter().filter(|x| x.rumpf.is_some()).collect();
        defs.sort_by_key(|x| x.fn_k);
        for fd in defs {
            let (auf, zu) = fd.rumpf.unwrap_or_default();
            let mut gen = fd.gen.clone();
            let mut selbst = None;
            if let Some(b) = fd.block {
                gen.extend(self.block(b).gen.iter().cloned());
                selbst = self.block_selbst(b);
            }
            let (rv, rb) = (f.toks[auf].von, f.toks[zu].bis);
            bereiche.push(FnBereich { von: f.toks[fd.fn_k].von, bis: rb, gen: gen.clone(), selbst: selbst.clone() });
            // Parameter
            let (pa, pz) = fd.param;
            let mut j = pa + 1;
            while j < pz {
                let ende = f.finde(j, pz, &[","], true).unwrap_or(pz);
                let doppel = f.finde(j, ende, &[":"], true);
                let muster_ende = doppel.unwrap_or(ende);
                let typ = |s: Option<&Typ>| doppel.and_then(|c| self.typ_aus(d, c + 1, ende, &gen, s));
                let namen: Vec<usize> = (j..muster_ende).filter(|&x| f.wort(x) && !SCHLUESSEL.contains(&f.s(x))).collect();
                if namen.len() == 1 && f.s(namen[0]) == "self" {
                    let t = if doppel.is_some() { typ(selbst.as_ref()) } else { selbst.clone() };
                    bind.push(Bindung { name: "self".into(), typ: t, von: rv, bis: rb, muster: (f.toks[j].von, f.toks[muster_ende - 1].bis) });
                } else {
                    let mut neu = Vec::new();
                    self.binde_muster(d, j, muster_ende, typ(selbst.as_ref()).as_ref(), &gen, selbst.as_ref(), (rv, rb), &mut neu);
                    for x in namen {
                        if !neu.iter().any(|b| b.name == f.s(x)) {
                            neu.push(Bindung { name: f.s(x).to_owned(), typ: None, von: rv, bis: rb, muster: (f.toks[x].von, f.toks[x].bis) });
                        }
                    }
                    bind.extend(neu);
                }
                j = ende + 1;
            }
            self.rumpf(d, auf, zu, &gen, selbst.as_ref(), &mut bind, &bereiche);
        }
        (bind, bereiche)
    }

    /// Geht einen Funktionsrumpf durch und legt alle Bindungen an
    #[allow(clippy::too_many_arguments)]
    fn rumpf(&self, d: usize, auf: usize, zu: usize, gen: &[String], selbst: Option<&Typ>, bind: &mut Vec<Bindung>, bereiche: &[FnBereich]) {
        let f = &self.dateien[d];
        let mut offen: Vec<usize> = vec![auf];
        let schluss = |offen: &[usize]| offen.last().map_or(f.toks[zu].bis, |&o| f.toks[f.paar[o].min(zu)].bis);
        let mut k = auf + 1;
        while k < zu {
            let s = f.s(k);
            let vorher = f.s(k - 1);
            match s {
                "(" | "[" | "{" => {
                    offen.push(k);
                    k += 1;
                    continue;
                }
                ")" | "]" | "}" => {
                    offen.pop();
                    k += 1;
                    continue;
                }
                _ => {}
            }
            // Einträge in einem Rumpf, die eigene Funktionen haben oder nichts binden: überspringen
            if (s == "fn" && f.wort(k + 1)) || (matches!(s, "impl" | "trait" | "mod" | "struct" | "enum") && matches!(vorher, "}" | ";" | "{" | "]")) {
                if let Some(o) = f.finde(k + 1, zu, &["{", ";"], true) {
                    k = if f.s(o) == "{" { f.paar[o] + 1 } else { o + 1 };
                    continue;
                }
            }
            if s == "macro_rules" && f.s(k + 1) == "!" {
                k = f.paar.get(k + 3).copied().filter(|&e| e != usize::MAX).map_or(k + 1, |e| e + 1);
                continue;
            }
            let sicht = Sicht { p: self, d, bind: &bind[..], fns: bereiche, konst: self.konst(d) };
            let mut neu: Vec<Bindung> = Vec::new();
            match s {
                "let" if !matches!(vorher, "if" | "while" | "&&") => {
                    // `#[cfg(…)] let x: u8 = …;`: gilt vielleicht gar nicht
                    let bedingt = vorher == "]" && f.paar[k - 1] != usize::MAX && f.s(f.paar[k - 1] + 1).starts_with("cfg");
                    let ende = f.finde(k + 1, zu, &[";"], false).unwrap_or(zu);
                    let muster_ende = f.finde(k + 1, ende, &[":", "="], false).unwrap_or(ende);
                    let gleich = f.finde(muster_ende, ende, &["="], true);
                    // `let … = x else { … };`
                    // let-else: der Wert darf in Rust nicht mit `}` enden, sonst ist es `if … else`
                    let wert_ende = gleich.and_then(|g| f.finde(g + 1, ende, &["else"], false)).filter(|&e| f.s(e - 1) != "}").unwrap_or(ende);
                    let typ = if bedingt {
                        None
                    } else if f.s(muster_ende) == ":" {
                        self.typ_aus(d, muster_ende + 1, gleich.unwrap_or(ende), gen, selbst)
                    } else {
                        gleich.and_then(|g| sicht.ausdruck(g + 1, wert_ende))
                    };
                    let von = f.toks[ende.min(zu)].bis;
                    self.binde_muster(d, k + 1, muster_ende, typ.as_ref(), gen, selbst, (von, schluss(&offen)), &mut neu);
                }
                // `if let` / `while let`: gilt im Block danach
                "let" => {
                    let gleich = f.finde(k + 1, zu, &["="], false).unwrap_or(zu);
                    let auf_k = f.finde(gleich, zu, &["{"], false);
                    let block = auf_k.map_or(zu, |b| f.paar[b]);
                    // bei `if let … = a && b` ist unklar, wo der Wert aufhört
                    let typ = auf_k.filter(|&b| f.finde(gleich + 1, b, &["&&", "||"], false).is_none()).and_then(|b| sicht.ausdruck(gleich + 1, b));
                    // im Wert selbst gilt noch der alte Name: `if let Some(x) = x`
                    let ab = auf_k.map_or(zu, |b| f.finde(gleich + 1, b, &["&&", "||"], false).unwrap_or(b));
                    self.binde_muster(d, k + 1, gleich, typ.as_ref(), gen, selbst, (f.toks[ab].von, f.toks[block.min(zu)].bis), &mut neu);
                }
                "for" if f.s(k + 1) != "<" => {
                    if let Some(in_k) = f.finde(k + 1, zu, &["in"], false) {
                        let auf_k = f.finde(in_k, zu, &["{"], false);
                        let block = auf_k.map_or(zu, |b| f.paar[b]);
                        let typ = auf_k.and_then(|b| sicht.ausdruck(in_k + 1, b)).and_then(|t| element(&t));
                        self.binde_muster(d, k + 1, in_k, typ.as_ref(), gen, selbst, (f.toks[auf_k.unwrap_or(zu)].von, f.toks[block.min(zu)].bis), &mut neu);
                    }
                }
                "match" => {
                    if let Some(o) = f.finde(k + 1, zu, &["{"], false) {
                        let wert = sicht.ausdruck(k + 1, o);
                        let c = f.paar[o];
                        let mut a = o + 1;
                        while a < c {
                            let Some(pfeil) = f.finde(a, c, &["=>"], false) else { break };
                            let muster_ende = f.finde(a, pfeil, &["if"], false).unwrap_or(pfeil);
                            let arm_ende = if f.s(pfeil + 1) == "{" { f.paar[pfeil + 1] } else { f.finde(pfeil + 1, c, &[","], false).unwrap_or(c) };
                            self.binde_muster(d, a, muster_ende, wert.as_ref(), gen, selbst, (f.toks[a].von, f.toks[arm_ende.min(c)].bis), &mut neu);
                            a = arm_ende + 1;
                            if f.s(a) == "," {
                                a += 1;
                            }
                        }
                    }
                }
                // Closure-Parameter: `|a, b: u8|` am Anfang eines Ausdrucks
                "|" if matches!(vorher, "(" | "," | "=" | "{" | ";" | "=>" | "move" | "return" | "[" | "&&" | "||" | "!" | ":") => {
                    if let Some(ende) = f.finde(k + 1, zu, &["|"], true) {
                        // ohne `{`: bis zum `,` oder `;` dahinter
                        let rumpf_ende = if f.s(ende + 1) == "{" { f.toks[f.paar[ende + 1].min(zu)].bis } else { f.finde(ende + 1, zu, &[",", ";"], true).map_or(usize::MAX, |e| f.toks[e].von).min(schluss(&offen)) };
                        let params = teile(f, k + 1, ende);
                        let erwartet = sicht.closure_params(k, params.len());
                        for (i, (j, e)) in params.into_iter().enumerate() {
                            let doppel = f.finde(j, e, &[":"], true);
                            let muster_ende = doppel.unwrap_or(e);
                            let typ = match doppel {
                                Some(c) => self.typ_aus(d, c + 1, e, gen, selbst),
                                None => erwartet.get(i).cloned().flatten(),
                            };
                            self.binde_muster(d, j, muster_ende, typ.as_ref(), gen, selbst, (f.toks[k].von, rumpf_ende), &mut neu);
                        }
                    }
                }
                // eigene Makros, die `let` enthalten, können übergebene Namen neu binden
                _ if f.wort(k) && f.s(k + 1) == "!" && self.let_makros.contains_key(s) => {
                    if let Some(e) = f.paar.get(k + 2).copied().filter(|&e| e != usize::MAX) {
                        for x in alle_namen(f, k + 3, e).map(|x| f.s(x).to_owned()) {
                            neu.push(Bindung { name: x, typ: None, von: f.toks[e].bis, bis: schluss(&offen), muster: (0, 0) });
                        }
                    }
                }
                _ => {}
            }
            bind.extend(neu);
            k += 1;
        }
    }
}

/// Der eine Name in einem Muster wie `x` oder `mut x`, sonst None
fn einzelner_name(f: &Datei, von: usize, bis: usize) -> Option<usize> {
    let teile: Vec<usize> = (von..bis).filter(|&x| !matches!(f.s(x), "mut" | "ref")).collect();
    match teile.as_slice() {
        [x] if f.wort(*x) && !SCHLUESSEL.contains(&f.s(*x)) => Some(*x),
        _ => None,
    }
}

/// Alle Namen, die ein Muster bindet. Lieber einer zu viel (der verdeckt dann nur) als einer zu wenig.
fn muster_namen(f: &Datei, von: usize, bis: usize) -> Vec<String> {
    // `S { feld: x }` bindet nur x
    alle_namen(f, von, bis).filter(|&x| f.s(x + 1) != ":").map(|x| f.s(x).to_owned()).collect()
}

fn alle_namen(f: &Datei, von: usize, bis: usize) -> impl Iterator<Item = usize> + '_ {
    (von..bis)
        .filter(|&x| f.wort(x) && !SCHLUESSEL.contains(&f.s(x)))
        .filter(|&x| !matches!(f.s(x + 1), "(" | "{" | "::" | "!") && (x == 0 || !matches!(f.s(x - 1), "::" | ".")))
}

fn sicht_typ_von(bind: &[Bindung], fns: &[FnBereich], konst: &HashMap<String, Typ>, name: &str, byte: usize) -> Option<Typ> {
    match sicht_bindung(bind, fns, name, byte) {
        Some(b) => b.typ.clone(),
        // keine Variable dieses Namens: Konstante der Datei
        None => fns.iter().any(|b| b.von <= byte && byte < b.bis).then(|| konst.get(name).cloned()).flatten(),
    }
}

/// Die Bindung, die `name` an Stelle `byte` meint
fn sicht_bindung<'a>(bind: &'a [Bindung], fns: &[FnBereich], name: &str, byte: usize) -> Option<&'a Bindung> {
    let fn_start = fns.iter().filter(|b| b.von <= byte && byte < b.bis).map(|b| b.von).max()?;
    bind.iter().filter(|b| b.name == name && b.von <= byte && byte < b.bis && b.von >= fn_start).max_by_key(|b| b.von)
}

/// Blick in eine Datei mit den Bindungen, die bis jetzt bekannt sind
struct Sicht<'a> {
    p: &'a Projekt,
    d: usize,
    bind: &'a [Bindung],
    fns: &'a [FnBereich],
    konst: &'a HashMap<String, Typ>,
}

impl Sicht<'_> {
    fn f(&self) -> &Datei {
        &self.p.dateien[self.d]
    }

    /// generische Namen und `Self` an Stelle `byte`
    fn umfeld(&self, byte: usize) -> (Vec<String>, Option<Typ>) {
        self.fns.iter().filter(|b| b.von <= byte && byte < b.bis).max_by_key(|b| b.von).map_or((Vec::new(), None), |b| (b.gen.clone(), b.selbst.clone()))
    }

    /// Typ eines ganzen Ausdrucks `von..bis`, nur bei eindeutigen Formen
    /// `match x { … }` oder `if c { … } else { … }` von `von` bis genau `bis`
    fn verzweigung(&self, von: usize, bis: usize) -> Option<Typ> {
        let f = self.f();
        let mut werte: Vec<Option<Typ>> = Vec::new();
        if f.s(von) == "match" {
            let o = f.finde(von + 1, bis, &["{"], false)?;
            let z = f.paar[o];
            if z.checked_add(1) != Some(bis) {
                return None; // `match … {}.len()` und Ähnliches: lieber nicht
            }
            let mut x = o + 1;
            while x < z {
                let pfeil = f.finde(x, z, &["=>"], false)?;
                let e = pfeil + 1;
                if f.s(e) == "{" {
                    let ende = f.paar[e];
                    werte.push(self.block_wert(e, ende)?);
                    x = ende + 1;
                    if f.s(x) == "," {
                        x += 1;
                    }
                } else {
                    let ende = f.finde(e, z, &[","], false).unwrap_or(z);
                    werte.push(self.zweig_wert(e, ende)?);
                    x = ende + 1;
                }
            }
        } else {
            // `if a { … } else if b { … } else { … }`: ohne `else` ist es kein Wert
            let mut k = von;
            loop {
                let o = f.finde(k + 1, bis, &["{"], false)?;
                let z = f.paar[o];
                werte.push(self.block_wert(o, z)?);
                if f.s(z + 1) != "else" {
                    return None;
                }
                if f.s(z + 2) == "if" {
                    k = z + 2;
                    continue;
                }
                if f.s(z + 2) != "{" || f.paar[z + 2].checked_add(1) != Some(bis) {
                    return None;
                }
                werte.push(self.block_wert(z + 2, f.paar[z + 2])?);
                break;
            }
        }
        // `None` in `werte` = springt ab (`return`, `panic!`, …) und zählt nicht
        let mut typen = werte.into_iter().flatten();
        let erst = typen.next()?;
        typen.try_fold(erst, |a, b| genauer(Some(a), Some(b)))
    }

    /// Wert eines Blocks `{ …; wert }` von `o` bis `z`: Some(None) = springt ab, None = unklar
    fn block_wert(&self, o: usize, z: usize) -> Option<Option<Typ>> {
        let f = self.f();
        if z == usize::MAX {
            return None;
        }
        let mut letzt = o; // letztes `;` auf oberster Ebene
        let mut x = o + 1;
        while x < z {
            match f.s(x) {
                "(" | "[" | "{" if f.paar[x] != usize::MAX => x = f.paar[x],
                ";" => letzt = x,
                _ => {}
            }
            x += 1;
        }
        if letzt + 1 < z {
            return self.zweig_wert(letzt + 1, z);
        }
        // nichts nach dem letzten `;`: `()`, außer die letzte Anweisung springt ab
        let anfang = (o + 1..letzt).rev().find(|&y| matches!(f.s(y), ";" | "}" | "{")).map_or(o + 1, |y| y + 1);
        if letzt > o && springt(f, anfang) {
            return Some(None);
        }
        if letzt == o && z == o + 1 || letzt > o {
            return Some(Some(Typ::mit("()", Vec::new())));
        }
        None
    }

    /// Wert eines Zweigs: Some(None) = springt ab, None = unklar
    fn zweig_wert(&self, von: usize, bis: usize) -> Option<Option<Typ>> {
        if springt(self.f(), von) {
            return Some(None);
        }
        self.ausdruck(von, bis).map(Some)
    }

    fn ausdruck(&self, mut von: usize, bis: usize) -> Option<Typ> {
        let f = self.f();
        while von < bis && matches!(f.s(von), "&" | "&&" | "mut") {
            von += 1;
        }
        if von >= bis {
            return None;
        }
        // `match`/`if … else` als Wert: alle Zweige, die nicht abspringen, haben sicher denselben Typ
        if matches!(f.s(von), "match" | "if") {
            return self.verzweigung(von, bis);
        }
        // Closures, Blöcke und Sprünge: kein einfacher Wert
        if matches!(f.s(von), "|" | "||" | "move" | "if" | "match" | "loop" | "while" | "for" | "return" | "break" | "continue" | "async" | "unsafe") {
            return None;
        }
        // Bereich `a..b` bindet am schwächsten
        if let Some(r) = f.finde(von, bis, &["..", "..="], false) {
            return self.bereich(von, r, bis);
        }
        if f.finde(von, bis, &["||", "&&", "==", "!="], false).is_some() {
            return Some(Typ::neu("bool", "bool"));
        }
        let ops = self.oben(von, bis);
        if ops.iter().any(|&k| matches!(f.s(k), "<" | ">")) {
            // `a < b` ist bool, `a << b` nicht
            let schieben = ops.iter().any(|&k| matches!(f.s(k), "<" | ">") && (f.s(k + 1) == f.s(k) || f.s(k - 1) == f.s(k)));
            return (!schieben).then(|| Typ::neu("bool", "bool"));
        }
        if ops.iter().any(|&k| !matches!(f.s(k), "+" | "-" | "*" | "/" | "%")) {
            return None;
        }
        if !ops.is_empty() {
            return self.rechnung(von, bis, &ops);
        }
        // `x as T`
        if let Some(a) = (von..bis).rev().find(|&x| f.s(x) == "as" && f.wort(x)).filter(|&a| self.schlicht(von, a)) {
            let (gen, selbst) = self.umfeld(f.toks[von].von);
            return self.p.typ_aus(self.d, a + 1, bis, &gen, selbst.as_ref());
        }
        let tok = f.toks[von];
        let roh = f.s(von);
        match roh {
            "-" | "!" => {
                let t = self.ausdruck(von + 1, bis)?;
                return (zahl_art(&t.kopf).is_some() || roh == "!" && t.kopf == "bool").then_some(t);
            }
            // `*x`: nur, wo x sicher eine Referenz war (diese Typen kann man selbst nicht dereferenzieren)
            "*" => {
                let t = self.ausdruck(von + 1, bis)?;
                let k = t.kopf.as_str();
                return (PRIMITIV.contains(&k) || zahl_art(k).is_some() || matches!(k, "Option" | "Result" | "()" | "HashMap" | "HashSet" | "BTreeMap" | "BTreeSet" | "VecDeque")).then_some(t);
            }
            "(" if f.paar[von] == bis - 1 => {
                let t = teile(f, von + 1, bis - 1);
                return match t.as_slice() {
                    [(a, b)] if f.s(bis - 2) != "," => self.ausdruck(*a, *b),
                    [] => Some(Typ::mit("()", Vec::new())),
                    _ => Some(Typ::mit("()", t.iter().map(|&(a, b)| self.ausdruck(a, b)).collect())),
                };
            }
            _ => {}
        }
        if von + 1 == bis {
            return match tok.art {
                Art::Text if roh.starts_with('"') || roh.starts_with('r') => Some(Typ::neu("str", "&str")),
                Art::Text if roh.starts_with('b') => Some(Typ::mit("[]", vec![Some(Typ::neu("u8", "u8"))])),
                // ohne Endung steht die genaue Breite nicht fest, aber sicher, dass es eine Zahl ist
                Art::Zahl => Some(PRIMITIV.iter().find(|p| roh.ends_with(**p) && !roh.starts_with("0x")).map_or_else(
                    || if !roh.starts_with("0x") && roh.contains(['.', 'e', 'E']) { Typ::neu("{komma}", "f64") } else { Typ::neu("{ganz}", "i32") },
                    |p| Typ::neu(p, p),
                )),
                Art::Wort if roh == "true" || roh == "false" => Some(Typ::neu("bool", "bool")),
                Art::Zeichen if !roh.starts_with('b') => Some(Typ::neu("char", "char")),
                Art::Zeichen => Some(Typ::neu("u8", "u8")),
                _ => self.kette(von, bis),
            };
        }
        // vec![…], format!(…): nur, wenn das Projekt sie nicht selbst neu definiert
        if f.wort(von) && f.s(von + 1) == "!" && f.paar.get(von + 2) == Some(&(bis - 1)) && !self.p.makros.contains_key(roh) {
            return match roh {
                "vec" if f.s(von + 2) == "[" => Some(Typ::mit("Vec", vec![self.erstes_element(von + 2)])),
                "format" => Some(Typ::neu("String", "String")),
                _ => None,
            };
        }
        if roh == "[" && f.paar[von] == bis - 1 {
            return Some(Typ::mit("[]", vec![self.erstes_element(von)]));
        }
        // Struct-Literal `Name { … }` oder `E::Variante { … }`
        if f.s(bis - 1) == "}" {
            let o = f.paar[bis - 1];
            if o != usize::MAX && o > von && (von..o).all(|x| f.wort(x) || f.s(x) == "::") {
                let (gen, selbst) = self.umfeld(tok.von);
                if o >= von + 3 {
                    let et = if o == von + 3 && f.s(von) == "Self" { selbst.clone() } else { self.p.typ_aus(self.d, von, o - 2, &gen, selbst.as_ref()) };
                    if let Some(et) = et.filter(|et| self.p.variante(et, f.s(o - 1)).is_some()) {
                        return Some(et);
                    }
                }
                return self.p.typ_aus(self.d, von, o, &gen, selbst.as_ref()).filter(|t| !t.kopf.starts_with("ext:") || o == von + 1);
            }
        }
        self.kette(von, bis)
    }

    /// Element-Typ von `[a, b]` / `[a; n]` (Klammer bei `o`): der des ersten Elements
    fn erstes_element(&self, o: usize) -> Option<Typ> {
        let f = self.f();
        let zu = f.paar[o];
        let ende = f.finde(o + 1, zu, &[",", ";"], true).unwrap_or(zu);
        self.ausdruck(o + 1, ende)
    }

    /// Satzzeichen auf oberster Ebene, die zwei Seiten verbinden (`a + b`, `a < b`), ohne Vorzeichen und Turbofish
    fn oben(&self, von: usize, bis: usize) -> Vec<usize> {
        let f = self.f();
        let mut out = Vec::new();
        let mut k = von;
        while k < bis {
            let s = f.s(k);
            match s {
                "(" | "[" | "{" => {
                    let p = f.paar[k];
                    if p == usize::MAX || p >= bis {
                        return vec![von];
                    }
                    k = p;
                }
                "<" if k > von && f.s(k - 1) == "::" => k = f.nach_generika(k) - 1,
                _ if f.toks[k].art == Art::Satz && k > von && !matches!(s, "." | "::" | "?" | "!") => {
                    // binär nur hinter etwas, das einen Wert beendet
                    let vor = f.toks[k - 1];
                    let ende = matches!(vor.art, Art::Wort | Art::Zahl | Art::Text | Art::Zeichen) || matches!(f.s(k - 1), ")" | "]" | "?" | ">");
                    if ende && !(matches!(s, "<" | ">") && f.s(k - 1) == s) {
                        out.push(k);
                    }
                }
                _ => {}
            }
            k += 1;
        }
        out
    }

    /// `a + b * c`: alles Zahlen derselben Art, oder `String + …`
    fn rechnung(&self, von: usize, bis: usize, ops: &[usize]) -> Option<Typ> {
        let mut grenzen = vec![von];
        for &o in ops {
            grenzen.push(o);
            grenzen.push(o + 1);
        }
        grenzen.push(bis);
        let mut erg: Option<Typ> = None;
        for (i, w) in grenzen.chunks(2).enumerate() {
            let t = self.ausdruck(w[0], w[1])?;
            if i == 0 && t.kopf == "String" && ops.iter().all(|&o| self.f().s(o) == "+") {
                return Some(t);
            }
            zahl_art(&t.kopf)?;
            erg = match erg {
                None => Some(t),
                e => Some(genauer(e, Some(t))?),
            };
        }
        erg
    }

    /// Vor einem `as`: nur Pfade, Aufrufe, Felder und Vorzeichen, keine Rechnung
    fn schlicht(&self, von: usize, bis: usize) -> bool {
        let f = self.f();
        let mut k = von;
        while k < bis {
            let s = f.s(k);
            if f.toks[k].art == Art::Satz {
                match s {
                    "(" | "[" | "{" => {
                        let p = f.paar[k];
                        if p == usize::MAX || p >= bis {
                            return false;
                        }
                        k = p;
                    }
                    "." | "::" | "?" => {}
                    "-" | "*" | "!" | "&" if k == von || matches!(f.s(k - 1), "-" | "*" | "!" | "&") => {}
                    "!" if f.wort(k - 1) && matches!(f.s(k + 1), "(" | "[" | "{") => {}
                    "<" if f.s(k - 1) == "::" => k = f.nach_generika(k) - 1,
                    _ => return false,
                }
            }
            k += 1;
        }
        true
    }

    /// `a..b`, `a..=b`, `a..`: ein Iterator, wenn die Seiten sicher Ganzzahlen oder Zeichen sind
    fn bereich(&self, von: usize, r: usize, bis: usize) -> Option<Typ> {
        if r == von {
            return None; // `..b` läuft nicht
        }
        let a = self.ausdruck(von, r);
        let b = if r + 1 < bis { self.ausdruck(r + 1, bis) } else { None };
        let el = genauer(a, b)?;
        (GANZ.contains(&el.kopf.as_str()) || el.kopf == "char").then(|| Typ::mit("Iterator", vec![Some(el)]))
    }

    /// `Typ::name(…)` eines std-Typs mit `n` Argumenten
    fn std_fn(&self, typ: &Typ, name: &str, n: usize, arg: impl Fn(usize) -> Option<Typ>) -> Option<Typ> {
        let k = typ.kopf.as_str();
        let t = |kopf: &str| Some(Typ::neu(kopf, kopf));
        let leer = || Some(Typ { args: Vec::new(), ..typ.clone() });
        match (k, name) {
            _ if KONSTRUIERBAR.contains(&k) && matches!(name, "new" | "with_capacity" | "default") => leer(),
            // `Vec::from(…)` kann vieles schlucken, der Typ bleibt Vec; das Element kennt man nur bei `Vec<u8>` geschrieben
            _ if KONSTRUIERBAR.contains(&k) && name == "from" => Some(typ.clone()),
            ("Box" | "Rc" | "Arc", "new") if n == 1 => {
                let innen = arg(0);
                Some(Typ { kopf: k.into(), text: k.into(), innen: innen.clone().map(Box::new), args: vec![innen] })
            }
            ("Cell" | "RefCell" | "Mutex" | "RwLock", "new") if n == 1 => Some(Typ::mit(k, vec![arg(0)])),
            ("PathBuf", "new" | "from") | ("OsString", "new" | "from") => leer(),
            ("Instant", "now") => leer(),
            ("Duration", "from_secs" | "from_millis" | "from_micros" | "from_nanos" | "from_secs_f32" | "from_secs_f64" | "new") => leer(),
            ("String", "from_utf8") => Some(Typ::mit("Result", vec![t("String"), None])),
            ("str", "from_utf8") => Some(Typ::mit("Result", vec![t("str"), None])),
            ("File", "open" | "create" | "create_new") if n == 1 => Some(Typ::mit("Result", vec![t("File"), None])),
            ("Path", "new") if n == 1 => t("Path"),
            ("char", "from_u32" | "from_digit") => Some(Typ::mit("Option", vec![t("char")])),
            _ if zahl_art(k).is_some() => match name {
                "from" => Some(typ.clone()),
                "try_from" | "from_str_radix" | "from_str" => Some(Typ::mit("Result", vec![Some(typ.clone()), None])),
                "max" | "min" if n == 2 => Some(typ.clone()),
                _ => None,
            },
            _ => None,
        }
    }

    /// Typen der Parameter einer Closure, die bei `k` (`|`) als Argument einer bekannten Methode steht
    fn closure_params(&self, k: usize, n: usize) -> Vec<Option<Typ>> {
        let f = self.f();
        let vor = if f.s(k - 1) == "move" { k - 2 } else { k - 1 };
        if f.s(vor) != "(" || vor < 3 || !f.wort(vor - 1) || f.s(vor - 2) != "." {
            return Vec::new();
        }
        let Some(recv) = f.anfang(vor - 3).and_then(|a| self.kette(a, vor - 2)) else { return Vec::new() };
        let recv = recv.mit_deref().last().copied().cloned().unwrap_or(recv);
        let m = f.s(vor - 1);
        let k = recv.kopf.as_str();
        let (a0, a1) = (recv.arg(0), recv.arg(1));
        let eins = |t: Option<Typ>| if n == 1 { vec![t] } else { Vec::new() };
        match (k, m) {
            ("Iterator", "map" | "for_each" | "filter" | "filter_map" | "flat_map" | "inspect" | "any" | "all" | "find" | "find_map" | "position" | "rposition" | "take_while" | "skip_while" | "map_while" | "max_by_key" | "min_by_key" | "partition" | "is_sorted_by_key" | "try_for_each") => eins(a0),
            ("Iterator", "max_by" | "min_by" | "reduce" | "is_sorted_by") if n == 2 => vec![a0.clone(), a0],
            ("Option", "map" | "and_then" | "filter" | "is_some_and" | "is_none_or" | "inspect" | "take_if") => eins(a0),
            ("Result", "map" | "and_then" | "is_ok_and" | "inspect") => eins(a0),
            ("Result", "map_err" | "or_else" | "is_err_and" | "unwrap_or_else" | "inspect_err") => eins(a1),
            ("Vec" | "[]" | "VecDeque", "retain" | "retain_mut" | "sort_by_key" | "sort_unstable_by_key" | "sort_by_cached_key" | "binary_search_by") => eins(a0),
            ("Vec" | "[]", "sort_by" | "sort_unstable_by" | "dedup_by") if n == 2 => vec![a0.clone(), a0],
            ("HashSet" | "BTreeSet", "retain") => eins(a0),
            ("HashMap" | "BTreeMap", "retain") if n == 2 => vec![a0, a1],
            _ => Vec::new(),
        }
    }

    /// `a.b.c()`, `f()`, `Typ::new()`, `"x".to_string()`, `v[0]`, `x?`: Kette von links nach rechts, nur sichere Schritte
    fn kette(&self, von: usize, bis: usize) -> Option<Typ> {
        let f = self.f();
        let byte = f.toks[von].von;
        let (gen, selbst) = self.umfeld(byte);
        let mut k = von;
        let gebunden = |name: &str| self.bind.iter().any(|b| b.name == name && b.von <= byte && byte < b.bis);
        let mut cur = if f.toks[k].art == Art::Text {
            k += 1;
            Typ::neu("str", "&str")
        } else if f.s(k) == "(" {
            let zu = f.paar[k];
            if zu == usize::MAX || zu >= bis {
                return None;
            }
            k = zu + 1;
            self.ausdruck(von, zu + 1)?
        } else {
            // Pfad sammeln
            let mut letzt_trenner = None;
            while f.wort(k) && f.s(k + 1) == "::" && f.wort(k + 2) {
                letzt_trenner = Some(k + 1);
                k += 2;
            }
            if !f.wort(k) {
                return None;
            }
            let name = f.s(k);
            if f.s(k + 1) == "(" {
                let zu = f.paar[k + 1];
                if zu == usize::MAX {
                    return None;
                }
                let t = match letzt_trenner {
                    // `f(…)`: eigene freie Funktion, wenn keine Variable (Closure) so heißt
                    None => {
                        if gebunden(name) {
                            return None;
                        }
                        match name {
                            "Some" | "Ok" | "Err" if !self.p.verdeckt(name) => {
                                let innen = self.ausdruck(k + 2, zu);
                                match name {
                                    "Some" => Typ::mit("Option", vec![innen]),
                                    "Ok" => Typ::mit("Result", vec![innen, None]),
                                    _ => Typ::mit("Result", vec![None, innen]),
                                }
                            }
                            _ => self.p.freie_fn(self.d, name)?,
                        }
                    }
                    // `Typ::fn(…)`, `E::Variante(…)`
                    Some(t) => {
                        let typ = if t == von + 1 && f.s(von) == "Self" { selbst.clone()? } else { self.p.typ_aus(self.d, von, t, &gen, selbst.as_ref())? };
                        let args = teile(f, k + 2, zu);
                        let arg = |i: usize| args.get(i).and_then(|&(x, y)| self.ausdruck(x, y));
                        if typ.aus_std() {
                            self.std_fn(&typ, name, args.len(), arg)?
                        } else if let Some(t) = std_modul_fn(&typ.kopf, name, args.len(), &arg) {
                            t
                        } else if typ.kopf.starts_with("std:") && typ.kopf.ends_with("::mem") {
                            match name {
                                "replace" => genauer(arg(0), arg(1))?,
                                "take" => arg(0)?,
                                _ => return None,
                            }
                        } else if typ.kopf.starts_with("std:") && typ.kopf.ends_with("::cmp") && matches!(name, "max" | "min") {
                            genauer(arg(0), arg(1))?
                        } else if typ.kopf.starts_with("crate::") {
                            match self.p.variante(&typ, name) {
                                Some((_, Variante::Tupel(_))) => typ,
                                Some(_) => return None,
                                None => self.p.eigene_methode(&typ, name)?,
                            }
                        } else {
                            return None;
                        }
                    }
                };
                k = zu + 1;
                t
            } else if let Some(t) = letzt_trenner {
                // `E::Variante`, `u8::MAX`
                k += 1;
                let typ = if t == von + 1 && f.s(von) == "Self" { selbst.clone()? } else { self.p.typ_aus(self.d, von, t, &gen, selbst.as_ref())? };
                if matches!(self.p.variante(&typ, name), Some((_, Variante::Leer))) || zahl_art(&typ.kopf).is_some() && matches!(name, "MAX" | "MIN" | "EPSILON" | "INFINITY" | "NEG_INFINITY" | "NAN") {
                    typ
                } else {
                    return None;
                }
            } else {
                k += 1;
                if name == "None" && !gebunden(name) && !self.p.verdeckt(name) {
                    Typ::mit("Option", vec![None])
                } else {
                    sicht_typ_von(self.bind, self.fns, self.konst, name, byte)?
                }
            }
        };
        while k < bis {
            match f.s(k) {
                "?" => {
                    if !matches!(cur.kopf.as_str(), "Option" | "Result") {
                        return None;
                    }
                    cur = cur.arg(0)?;
                    k += 1;
                }
                "[" => {
                    let zu = f.paar[k];
                    if zu == usize::MAX {
                        return None;
                    }
                    let bereich = f.finde(k + 1, zu, &["..", "..="], false).is_some();
                    cur = cur.mit_deref().into_iter().find_map(|t| index(t, bereich))?;
                    k = zu + 1;
                }
                "." if f.toks.get(k + 1).is_some_and(|t| t.art == Art::Zahl) => {
                    let i: usize = f.s(k + 1).parse().ok()?;
                    cur = if cur.kopf == "()" { cur.arg(i)? } else { cur.mit_deref().into_iter().find_map(|t| self.p.feld(t, f.s(k + 1)))? };
                    k += 2;
                }
                "." if f.wort(k + 1) => {
                    let name = f.s(k + 1);
                    let mut auf = k + 2;
                    let mut turbo = None;
                    if f.s(auf) == "::" && f.s(auf + 1) == "<" {
                        let nach = f.nach_generika(auf + 1);
                        turbo = self.p.typ_aus(self.d, auf + 2, nach - 1, &gen, selbst.as_ref());
                        auf = nach;
                    }
                    if f.s(auf) == "(" {
                        let zu = f.paar[auf];
                        if zu == usize::MAX {
                            return None;
                        }
                        let bereich = f.finde(auf + 1, zu, &["..", "..="], false).is_some();
                        cur = self.methode(&cur, name, turbo, bereich)?;
                        k = zu + 1;
                    } else if auf == k + 2 {
                        cur = cur.mit_deref().into_iter().find_map(|t| self.p.feld(t, name))?;
                        k += 2;
                    } else {
                        return None;
                    }
                }
                _ => return None,
            }
        }
        Some(cur)
    }

    /// Rückgabe einer Methode, nur wenn sicher. `turbo`: `::<T>`, `bereich`: das Argument ist ein Bereich (`get(1..)`)
    fn methode(&self, typ: &Typ, name: &str, turbo: Option<Typ>, bereich: bool) -> Option<Typ> {
        if typ.kopf.starts_with("crate::") {
            return self.p.eigene_methode(typ, name);
        }
        if !typ.aus_std() {
            return None;
        }
        let k = typ.kopf.as_str();
        // durch Box/Rc/Arc zur Methode des Inhalts
        if matches!(k, "Box" | "Rc" | "Arc") {
            return match name {
                "clone" => Some(typ.clone()),
                "as_ref" | "as_mut" | "into" | "borrow" | "borrow_mut" | "leak" | "into_raw" | "downcast" | "into_inner" | "get_mut" | "make_mut" | "try_unwrap" | "downgrade" => None,
                _ => self.methode(typ.innen.as_deref()?, name, turbo, bereich),
            };
        }
        let t = |kopf: &str| Some(Typ::neu(kopf, kopf));
        let mit = |kopf: &str, args: Vec<Option<Typ>>| Some(Typ::mit(kopf, args));
        let (a0, a1) = (typ.arg(0), typ.arg(1));
        let liste = matches!(k, "Vec" | "[]" | "VecDeque");
        let karte = KARTE.contains(&k);
        let ganz = GANZ.contains(&k);
        let komma = KOMMA.contains(&k);
        let char_t = || Some(Typ::neu("char", "char"));
        let str_t = || Some(Typ::neu("str", "&str"));
        match name {
            "clone" => return Some(typ.clone()),
            "to_string" => return t("String"),
            _ => {}
        }
        match k {
            "str" | "String" => match name {
                "to_owned" | "to_lowercase" | "to_uppercase" | "repeat" | "replace" | "replacen" | "to_ascii_lowercase" | "to_ascii_uppercase" => t("String"),
                "as_str" | "trim" | "trim_start" | "trim_end" | "trim_matches" | "trim_start_matches" | "trim_end_matches" => str_t(),
                "len" | "capacity" => t("usize"),
                "is_empty" | "starts_with" | "ends_with" | "contains" | "is_char_boundary" | "eq_ignore_ascii_case" | "is_ascii" => t("bool"),
                "chars" => mit("Iterator", vec![char_t()]),
                "bytes" => mit("Iterator", vec![t("u8")]),
                "char_indices" => mit("Iterator", vec![mit("()", vec![t("usize"), char_t()])]),
                "lines" | "split_whitespace" | "split_ascii_whitespace" | "split" | "rsplit" | "splitn" | "rsplitn" | "split_terminator" | "split_inclusive" | "matches" => mit("Iterator", vec![str_t()]),
                "drain" if k == "String" => mit("Iterator", vec![char_t()]),
                "find" | "rfind" => mit("Option", vec![t("usize")]),
                "strip_prefix" | "strip_suffix" => mit("Option", vec![str_t()]),
                "split_once" | "rsplit_once" => mit("Option", vec![mit("()", vec![str_t(), str_t()])]),
                "parse" => mit("Result", vec![turbo, None]),
                "as_bytes" => mit("[]", vec![t("u8")]),
                "pop" if k == "String" => mit("Option", vec![char_t()]),
                _ => None,
            },
            _ if FOLGE.contains(&k) || karte => match name {
                "len" | "capacity" => t("usize"),
                "is_empty" | "contains" | "contains_key" | "starts_with" | "ends_with" => t("bool"),
                "iter" | "iter_mut" | "into_iter" | "drain" => mit("Iterator", vec![if karte { mit("()", vec![a0, a1]) } else { a0 }]),
                "keys" | "into_keys" if karte => mit("Iterator", vec![a0]),
                "values" | "values_mut" | "into_values" if karte => mit("Iterator", vec![a1]),
                "get" | "get_mut" | "remove" | "insert" if karte => mit("Option", vec![a1]),
                "get" | "get_mut" if liste => mit("Option", vec![if bereich { mit("[]", vec![a0]) } else { a0 }]),
                "get" | "take" if matches!(k, "HashSet" | "BTreeSet") => mit("Option", vec![a0]),
                "first" | "last" | "first_mut" | "last_mut" if matches!(k, "Vec" | "[]" | "BTreeSet") => mit("Option", vec![a0]),
                "front" | "back" | "front_mut" | "back_mut" | "pop_front" | "pop_back" if matches!(k, "VecDeque" | "LinkedList") => mit("Option", vec![a0]),
                "pop" | "peek" if matches!(k, "Vec" | "BinaryHeap") => mit("Option", vec![a0]),
                "insert" | "remove" if matches!(k, "HashSet" | "BTreeSet") => t("bool"),
                "remove" | "swap_remove" if k == "Vec" => a0,
                "windows" | "chunks" | "chunks_exact" | "rchunks" if matches!(k, "Vec" | "[]") => mit("Iterator", vec![mit("[]", vec![a0])]),
                "to_vec" if matches!(k, "Vec" | "[]") => mit("Vec", vec![a0]),
                "as_slice" | "as_mut_slice" if k == "Vec" => mit("[]", vec![a0]),
                "binary_search" if matches!(k, "Vec" | "[]") => mit("Result", vec![t("usize"), t("usize")]),
                _ => None,
            },
            "Iterator" => match name {
                "filter" | "skip" | "take" | "rev" | "peekable" | "step_by" | "skip_while" | "take_while" | "inspect" | "fuse" | "chain" | "cloned" | "copied" | "by_ref" | "cycle" => Some(typ.clone()),
                "map" | "filter_map" | "flat_map" | "flatten" | "zip" | "scan" | "map_while" => mit("Iterator", vec![None]),
                "enumerate" => mit("Iterator", vec![mit("()", vec![t("usize"), a0])]),
                "next" | "last" | "nth" | "max" | "min" | "find" | "max_by_key" | "min_by_key" | "max_by" | "min_by" | "reduce" | "next_back" | "nth_back" => mit("Option", vec![a0]),
                "position" | "rposition" => mit("Option", vec![t("usize")]),
                "find_map" => mit("Option", vec![None]),
                "count" => t("usize"),
                "any" | "all" => t("bool"),
                // `collect::<Vec<_>>()`: das `_` ist das Element
                "collect" => turbo.map(|mut z| {
                    if FOLGE.contains(&z.kopf.as_str()) && z.args.first().is_some_and(Option::is_none) {
                        z.args[0] = a0;
                    }
                    z
                }),
                "sum" | "product" => turbo,
                _ => None,
            },
            "Option" => match name {
                "unwrap" | "expect" | "unwrap_or" | "unwrap_or_default" | "unwrap_or_else" | "unwrap_unchecked" | "get_or_insert" | "get_or_insert_with" | "insert" => a0,
                "as_ref" | "as_mut" | "filter" | "take" | "or" | "or_else" | "xor" | "cloned" | "copied" | "inspect" | "take_if" => Some(typ.clone()),
                "map" | "and_then" | "zip" | "and" => mit("Option", vec![None]),
                "ok_or" | "ok_or_else" => mit("Result", vec![a0, None]),
                "is_some" | "is_none" | "is_some_and" | "is_none_or" => t("bool"),
                "iter" | "iter_mut" | "into_iter" => mit("Iterator", vec![a0]),
                _ => None,
            },
            "Result" => match name {
                "unwrap" | "expect" | "unwrap_or" | "unwrap_or_default" | "unwrap_or_else" => a0,
                "unwrap_err" | "expect_err" => a1,
                "ok" => mit("Option", vec![a0]),
                "err" => mit("Option", vec![a1]),
                "map" | "and_then" => mit("Result", vec![None, a1]),
                "map_err" | "or_else" => mit("Result", vec![a0, None]),
                "as_ref" | "as_mut" | "inspect" | "inspect_err" => Some(typ.clone()),
                "is_ok" | "is_err" | "is_ok_and" | "is_err_and" => t("bool"),
                "iter" | "into_iter" => mit("Iterator", vec![a0]),
                _ => None,
            },
            "char" => match name {
                "to_ascii_uppercase" | "to_ascii_lowercase" => char_t(),
                "to_uppercase" | "to_lowercase" => mit("Iterator", vec![char_t()]),
                "to_digit" => mit("Option", vec![t("u32")]),
                "len_utf8" | "len_utf16" => t("usize"),
                n if n.starts_with("is_") || n == "eq_ignore_ascii_case" => t("bool"),
                _ => None,
            },
            _ if ganz || komma => match name {
                "abs" | "pow" | "min" | "max" | "clamp" | "signum" | "wrapping_add" | "wrapping_sub" | "wrapping_mul" | "wrapping_neg" | "saturating_add" | "saturating_sub" | "saturating_mul" | "rem_euclid" | "div_euclid" | "rotate_left" | "rotate_right" | "swap_bytes" | "reverse_bits" | "isqrt" | "next_power_of_two" | "to_ascii_uppercase" | "to_ascii_lowercase" => Some(typ.clone()),
                "count_ones" | "count_zeros" | "leading_zeros" | "trailing_zeros" | "ilog2" | "ilog10" if ganz => t("u32"),
                "checked_add" | "checked_sub" | "checked_mul" | "checked_div" | "checked_rem" | "checked_pow" | "checked_neg" if ganz => mit("Option", vec![Some(typ.clone())]),
                "sqrt" | "floor" | "ceil" | "round" | "trunc" | "fract" | "powi" | "powf" | "sin" | "cos" | "tan" | "exp" | "ln" | "log10" | "log2" | "to_degrees" | "to_radians" | "recip" | "cbrt" | "hypot" | "atan2" | "mul_add" if komma => Some(typ.clone()),
                n if n.starts_with("is_") => t("bool"),
                _ => None,
            },
            _ => None,
        }
    }
}

/// `x[i]` / `x[a..b]`
fn index(t: &Typ, bereich: bool) -> Option<Typ> {
    match t.kopf.as_str() {
        "Vec" | "[]" | "VecDeque" if bereich => Some(Typ::mit("[]", vec![t.arg(0)])),
        "Vec" | "[]" | "VecDeque" => t.arg(0),
        "HashMap" | "BTreeMap" if !bereich => t.arg(1),
        "str" | "String" if bereich => Some(Typ::neu("str", "&str")),
        _ => None,
    }
}

/// Teile zwischen Kommas auf oberster Ebene in `von..bis` (ein Komma am Ende zählt nicht)
fn teile(f: &Datei, von: usize, bis: usize) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut j = von;
    while j < bis {
        let e = f.finde(j, bis, &[","], true).unwrap_or(bis);
        out.push((j, e));
        j = e + 1;
    }
    out
}

fn paare(t: &str, toks: &[Tok]) -> Vec<usize> {
    let mut p = vec![usize::MAX; toks.len()];
    let mut st: Vec<usize> = Vec::new();
    for (k, tok) in toks.iter().enumerate() {
        if tok.art != Art::Satz {
            continue;
        }
        match &t[tok.von..tok.bis] {
            "(" | "[" | "{" => st.push(k),
            ")" | "]" | "}" => {
                if let Some(o) = st.pop() {
                    p[o] = k;
                    p[k] = o;
                }
            }
            _ => {}
        }
    }
    p
}

/// Liest einen `use`-Baum: `a::b::{c, d as e, f::*}`
fn use_baum(f: &Datei, k: &mut usize, praefix: &str, imp: &mut Vec<(String, String)>, globs: &mut Vec<String>) {
    let verbinde = |p: &str, n: &str| if p.is_empty() { n.to_owned() } else { format!("{p}::{n}") };
    let mut pfad = praefix.to_owned();
    while *k < f.toks.len() {
        match f.s(*k) {
            "::" => *k += 1,
            "*" => {
                globs.push(pfad.clone());
                *k += 1;
                return;
            }
            "{" => {
                let ende = f.paar[*k];
                if ende == usize::MAX {
                    return;
                }
                *k += 1;
                while *k < ende {
                    use_baum(f, k, &pfad, imp, globs);
                    if f.s(*k) == "," {
                        *k += 1;
                    }
                }
                *k = ende + 1;
                return;
            }
            _ if f.wort(*k) => {
                let name = f.s(*k).to_owned();
                *k += 1;
                if f.s(*k) == "::" {
                    pfad = verbinde(&pfad, &name);
                    *k += 1;
                    continue;
                }
                let (n, voll) = if name == "self" { (pfad.rsplit("::").next().unwrap_or("").to_owned(), pfad.clone()) } else { (name.clone(), verbinde(&pfad, &name)) };
                let alias = if f.s(*k) == "as" {
                    *k += 2;
                    f.s(*k - 1).to_owned()
                } else {
                    n
                };
                if alias != "_" && !alias.is_empty() {
                    imp.push((alias, voll));
                }
                return;
            }
            _ => {
                *k += 1;
                return;
            }
        }
    }
}

/// Felder eines Structs ab `k` (hinter dem Namen): `<T> where … { a: T, pub b: Vec<u8> }`
fn struct_felder(f: &Datei, d: usize, k: usize) -> Option<StructDef> {
    let gen = f.generika(k);
    let start = if f.s(k) == "<" { f.nach_generika(k) } else { k };
    let o = f.finde(start, f.toks.len(), &["{", "(", ";"], true)?;
    if f.s(o) == ";" || f.paar[o] == usize::MAX {
        return None;
    }
    // Tupel-Struct: Felder heißen 0, 1, …
    let felder = if f.s(o) == "(" {
        teile(f, o + 1, f.paar[o]).into_iter().enumerate().map(|(i, (x, y))| (i.to_string(), ohne_vorspann(f, x), y)).collect()
    } else {
        felder_in(f, o, f.paar[o])
    };
    Some(StructDef { datei: d, gen, felder })
}

/// Attribute und Sichtbarkeit ab `a` überspringen
fn ohne_vorspann(f: &Datei, mut a: usize) -> usize {
    loop {
        if f.s(a) == "#" && f.s(a + 1) == "[" && f.paar[a + 1] != usize::MAX {
            a = f.paar[a + 1] + 1;
        } else if f.s(a) == "pub" {
            a = if f.s(a + 1) == "(" && f.paar[a + 1] != usize::MAX { f.paar[a + 1] + 1 } else { a + 1 };
        } else {
            return a;
        }
    }
}

/// `{ a: T, pub b: U }` zwischen den Klammern `o` und `zu`
fn felder_in(f: &Datei, o: usize, zu: usize) -> Vec<(String, usize, usize)> {
    let mut felder = Vec::new();
    for (j, ende) in teile(f, o + 1, zu) {
        let a = ohne_vorspann(f, j);
        if f.wort(a) && f.s(a + 1) == ":" {
            felder.push((f.s(a).to_owned(), a + 2, ende));
        }
    }
    felder
}

/// Typ eines Feldes nach Name (für Muster mit `{ feld, … }`)
type FeldTyp<'a> = Box<dyn Fn(&str) -> Option<Typ> + 'a>;

/// Springt der Ausdruck bei `k` weg, statt einen Wert zu haben?
fn springt(f: &Datei, k: usize) -> bool {
    matches!(f.s(k), "return" | "break" | "continue") || f.s(k + 1) == "!" && matches!(f.s(k), "panic" | "unreachable" | "todo" | "unimplemented")
}

/// Freie Funktionen aus std-Modulen (`fs::read_to_string`, `env::var`, `iter::once`): Rückgabe, wenn sicher
fn std_modul_fn(kopf: &str, name: &str, n: usize, arg: &dyn Fn(usize) -> Option<Typ>) -> Option<Typ> {
    let t = |k: &str| Some(Typ::neu(k, k));
    let ergebnis = |ok: Option<Typ>| Some(Typ::mit("Result", vec![ok, None]));
    let nichts = || Some(Typ::mit("()", Vec::new()));
    let modul = kopf.strip_prefix("std:")?.trim_start_matches("std::").trim_start_matches("core::").trim_start_matches("alloc::");
    match (modul, name, n) {
        ("fs", "read_to_string", 1) => ergebnis(t("String")),
        ("fs", "read", 1) => ergebnis(Some(Typ::mit("Vec", vec![t("u8")]))),
        ("fs", "write" | "rename" | "hard_link", 2) | ("fs", "create_dir" | "create_dir_all" | "remove_file" | "remove_dir" | "remove_dir_all", 1) => ergebnis(nichts()),
        ("fs", "copy", 2) => ergebnis(t("u64")),
        ("fs", "canonicalize", 1) => ergebnis(t("PathBuf")),
        ("env", "var", 1) => ergebnis(t("String")),
        ("env", "var_os", 1) => Some(Typ::mit("Option", vec![t("OsString")])),
        ("env", "args", 0) => Some(Typ::mit("Iterator", vec![t("String")])),
        ("env", "current_dir" | "current_exe", 0) => ergebnis(t("PathBuf")),
        ("env", "temp_dir", 0) => t("PathBuf"),
        ("iter", "once" | "repeat", 1) => Some(Typ::mit("Iterator", vec![arg(0)])),
        ("str", "from_utf8", 1) => ergebnis(t("str")),
        ("char", "from_u32" | "from_digit", _) => Some(Typ::mit("Option", vec![t("char")])),
        _ => None,
    }
}

/// Steht vor `struct`/`enum` bei `k` ein `#[derive(…, Copy, …)]`?
fn hat_derive_copy(f: &Datei, k: usize) -> bool {
    let mut j = k;
    // Sichtbarkeit davor überspringen: `pub`, `pub(crate)`
    if j > 0 && f.s(j - 1) == ")" && f.paar[j - 1] != usize::MAX && f.paar[j - 1] > 0 && f.s(f.paar[j - 1] - 1) == "pub" {
        j = f.paar[j - 1] - 1;
    } else if j > 0 && f.s(j - 1) == "pub" {
        j -= 1;
    }
    while j > 1 && f.s(j - 1) == "]" {
        let o = f.paar[j - 1];
        if o == usize::MAX || o == 0 || f.s(o - 1) != "#" {
            return false;
        }
        if f.s(o + 1) == "derive" && f.s(o + 2) == "(" && (o + 3..j - 1).any(|x| f.s(x) == "Copy") {
            return true;
        }
        j = o - 1;
    }
    false
}

/// Varianten eines Enums ab `k` (hinter dem Namen)
fn enum_varianten(f: &Datei, d: usize, k: usize) -> Option<EnumDef> {
    let gen = f.generika(k);
    let start = if f.s(k) == "<" { f.nach_generika(k) } else { k };
    let o = f.finde(start, f.toks.len(), &["{", ";"], true)?;
    if f.s(o) != "{" || f.paar[o] == usize::MAX {
        return None;
    }
    let mut varianten = Vec::new();
    for (j, ende) in teile(f, o + 1, f.paar[o]) {
        let a = ohne_vorspann(f, j);
        if !f.wort(a) {
            continue;
        }
        let zu = f.paar.get(a + 1).copied().unwrap_or(usize::MAX);
        let v = match f.s(a + 1) {
            "(" if zu != usize::MAX && zu < ende => Variante::Tupel(teile(f, a + 2, zu).into_iter().map(|(x, y)| (ohne_vorspann(f, x), y)).collect()),
            "{" if zu != usize::MAX && zu < ende => Variante::Felder(felder_in(f, a + 1, zu)),
            _ => Variante::Leer,
        };
        varianten.push((f.s(a).to_owned(), v));
    }
    Some(EnumDef { datei: d, auf: o, gen, varianten })
}

/// `fn name<…>(…) -> R where … { … }` ab dem `fn` bei `k`
fn fn_def(f: &Datei, d: usize, k: usize) -> Option<FnDef> {
    let name = f.s(k + 1).to_owned();
    let gen = f.generika(k + 2);
    let pa = if f.s(k + 2) == "<" { f.nach_generika(k + 2) } else { k + 2 };
    if f.s(pa) != "(" || f.paar[pa] == usize::MAX {
        return None;
    }
    let pz = f.paar[pa];
    let schluss = f.finde(pz + 1, f.toks.len(), &["{", ";"], true)?;
    let ret = (f.s(pz + 1) == "->").then(|| (pz + 2, f.finde(pz + 2, schluss, &["where"], true).unwrap_or(schluss)));
    let rumpf = (f.s(schluss) == "{" && f.paar[schluss] != usize::MAX).then(|| (schluss, f.paar[schluss]));
    Some(FnDef { datei: d, name, fn_k: k, param: (pa, pz), rumpf, ret, gen, block: None, lokal: false })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arten(t: &str) -> Vec<(Art, &str)> {
        lexen(t).into_iter().map(|x| (x.art, &t[x.von..x.bis])).collect()
    }

    /// Eine Datei austauschen muss dasselbe ergeben wie alles neu lesen, auch wenn andere Dateien davon abhängen
    #[test]
    fn ersetzen_wie_neu_gelesen() {
        let haupt = "mod typen;\nuse typen::Baum;\nfn f(b: Baum) {\n    let h = b.hoehe();\n    let o = Some(1u8);\n    m!(o);\n    /*A*/\n}\n";
        let a = "pub struct Baum { pub n: u8 }\nimpl Baum {\n    pub fn hoehe(&self) -> u32 { 1 }\n}\n";
        let varianten = [
            a.to_owned(),
            a.replace("u32", "String"),
            format!("{a}pub enum E {{ Some(u8) }}\nmacro_rules! m {{ ($x:ident) => {{ let $x = 1; }} }}\n"),
            format!("{a}mod innen {{ pub struct Baum; }}\n"),
            String::new(),
        ];
        let texte = |b: &str| [("src/main.rs".to_owned(), haupt.to_owned()), ("src/typen.rs".to_owned(), b.to_owned())];
        let stand = |p: &Projekt| {
            let ort = haupt.find("/*A*/").unwrap();
            let mut namen: Vec<String> = p.fn_index.iter().filter(|(_, v)| !v.is_empty()).map(|(n, v)| format!("{n}{}", v.len())).collect();
            namen.extend([&p.defs, &p.varianten, &p.module, &p.makros, &p.let_makros].iter().enumerate().flat_map(|(i, m)| m.iter().map(move |(n, z)| format!("{i}{n}{z}"))));
            namen.extend(p.enums.keys().cloned());
            namen.sort();
            (["b", "h", "o"].map(|n| p.typ_von("src/main.rs", n, ort).map(|t| t.kopf)), namen)
        };
        let mut p = Projekt::neu(&texte(a));
        assert_eq!(stand(&p).0[1].as_deref(), Some("u32"));
        for von in &varianten {
            for nach in &varianten {
                p.ersetzen("src/typen.rs", von);
                p.ersetzen("src/typen.rs", nach);
                assert_eq!(stand(&p), stand(&Projekt::neu(&texte(nach))), "{von}\n→\n{nach}");
            }
        }
    }

    #[test]
    fn lexer() {
        use Art::*;
        assert_eq!(arten("let s = \"a\\\"b\"; // weg"), [(Wort, "let"), (Wort, "s"), (Satz, "="), (Text, "\"a\\\"b\""), (Satz, ";")]);
        assert_eq!(arten("r#\"x\"y\"# 'a' '\\'' 'b b'x'"), [(Text, "r#\"x\"y\"#"), (Zeichen, "'a'"), (Zeichen, "'\\''"), (Leben, "'b"), (Zeichen, "b'x'")]);
        assert_eq!(arten("/* a /* b */ c */ x"), [(Wort, "x")]);
        assert_eq!(arten("1..2 t.0.1 1.5e-3f64 0x1F"), [(Zahl, "1"), (Satz, ".."), (Zahl, "2"), (Wort, "t"), (Satz, "."), (Zahl, "0"), (Satz, "."), (Zahl, "1"), (Zahl, "1.5e-3f64"), (Zahl, "0x1F")]);
        assert_eq!(arten("a::b -> Vec<Vec<u8>>")[9..], [(Satz, ">"), (Satz, ">")]);
        assert_eq!(arten("größe r#type"), [(Wort, "größe"), (Wort, "r#type")]);
    }

    /// Typ von `name` an der Stelle, wo `marke` in der Datei steht
    fn typ_bei(texte: &[(&str, &str)], marke: &str, name: &str) -> Option<String> {
        let t: Vec<(String, String)> = texte.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
        let p = Projekt::neu(&t);
        let byte = texte[0].1.find(marke).expect("Marke fehlt");
        p.typ_von(texte[0].0, name, byte).map(|t| t.kopf)
    }

    fn eins(text: &str, marke: &str, name: &str) -> Option<String> {
        typ_bei(&[("src/main.rs", text)], marke, name)
    }

    #[test]
    fn match_und_if_als_wert() {
        let t = "fn f(o: Option<u8>, b: bool, v: Vec<String>) -> u8 {\n    let a = match o { Some(_) => 1u8, None => 0 };\n    let c = if b { \"ja\" } else { \"nein\" };\n    let d = match b { true => v.len(), false => return 0 };\n    let e = if b { 1 } else if v.is_empty() { 2 } else { panic!(\"x\") };\n    let g = match o { Some(_) => 1u8, None => \"x\" };\n    let h = if b { 1u8 };\n    let i = match o { Some(_) => { let z = 1; v.len() } None => { 0 } };\n    let j = if b { v.len() } else { unbekannt() };\n    let k = match o { Some(_) => {} None => {} };\n    /*A*/\n    0\n}\n";
        let p = Projekt::neu(&[("src/main.rs".into(), t.into())]);
        let typ = |name: &str| p.typ_von("src/main.rs", name, t.find("/*A*/").expect("Marke")).and_then(|x| x.anzeige());
        assert_eq!(typ("a").as_deref(), Some("u8"));
        assert_eq!(typ("c").as_deref(), Some("str"));
        assert_eq!(typ("d").as_deref(), Some("usize")); // `return` zählt nicht
        assert_eq!(typ("e").as_deref(), Some("{Ganzzahl}"));
        assert_eq!(typ("g"), None); // Zweige passen nicht zusammen
        assert_eq!(typ("h"), None); // ohne else
        assert_eq!(typ("i").as_deref(), Some("usize"));
        assert_eq!(typ("j"), None); // ein Zweig unklar
        assert_eq!(typ("k").as_deref(), Some("()"));
    }

    #[test]
    fn std_funktionen() {
        let t = "use std::fs;\nuse std::fs::File;\nuse std::env;\nfn f() {\n    let a = fs::read_to_string(\"x\");\n    let b = std::fs::read(\"x\").unwrap();\n    let c = env::var(\"HOME\").unwrap_or_default();\n    let d = File::open(\"x\")?;\n    let e = std::str::from_utf8(&b);\n    let g = std::iter::once(5u8);\n    let h = env::args().skip(1);\n    let i = fs::write(\"x\", \"y\");\n    /*A*/\n}\n";
        let typ = |name: &str| {
            let p = Projekt::neu(&[("src/main.rs".into(), t.into())]);
            p.typ_von("src/main.rs", name, t.find("/*A*/").expect("Marke")).and_then(|x| x.anzeige())
        };
        assert_eq!(typ("a").as_deref(), Some("Result<String, _>"));
        assert_eq!(typ("b").as_deref(), Some("Vec<u8>"));
        assert_eq!(typ("c").as_deref(), Some("String"));
        assert_eq!(typ("d").as_deref(), Some("File"));
        assert_eq!(typ("e").as_deref(), Some("Result<str, _>"));
        assert_eq!(typ("g").as_deref(), Some("impl Iterator<Item = u8>"));
        assert_eq!(typ("h").as_deref(), Some("impl Iterator<Item = String>"));
        assert_eq!(typ("i").as_deref(), Some("Result<(), _>"));
        // eigenes Modul `fs`: nicht das aus std
        let eigen = "mod fs;\nfn f() {\n    let a = fs::read_to_string(\"x\");\n    /*A*/\n}\n";
        let p = Projekt::neu(&[("src/main.rs".into(), eigen.into()), ("src/fs.rs".into(), "pub fn read_to_string(_: &str) -> u8 { 0 }\n".into())]);
        assert_ne!(p.typ_von("src/main.rs", "a", eigen.find("/*A*/").unwrap()).and_then(|x| x.anzeige()).as_deref(), Some("Result<String, _>"));
    }

    #[test]
    fn typ_unter_der_maus() {
        let t = "fn f(v: Vec<u8>, n: &[String]) {\n    let w = v.iter().map(|x| *x + 1);\n    let s = n.len();\n    let o = v.first();\n    let k = (1, 2.0);\n}\n";
        let p = Projekt::neu(&[("src/main.rs".into(), t.into())]);
        let bei = |wo: &str, plus: usize| p.typ_am_wort("src/main.rs", t.find(wo).expect("da") + plus).and_then(|t| t.anzeige());
        assert_eq!(bei("v.iter", 0).as_deref(), Some("Vec<u8>"));
        assert_eq!(bei("len()", 1).as_deref(), Some("usize"));
        assert_eq!(bei("len()", 3).as_deref(), Some("usize")); // direkt hinter dem Wort
        assert_eq!(bei("first", 0).as_deref(), Some("Option<u8>"));
        assert_eq!(bei("n.len", 0).as_deref(), Some("[String]"));
        assert_eq!(bei("let s", 4).as_deref(), Some("usize"));
        assert_eq!(bei("let k", 4).as_deref(), Some("({Ganzzahl}, {Kommazahl})"));
        assert_eq!(bei("let w", 4).as_deref(), Some("impl Iterator<Item = _>")); // `*x + 1`: Ergebnis nicht sicher genug
        assert_eq!(bei("|x|", 1).as_deref(), Some("u8"));
        assert_eq!(bei("n: &", 0).as_deref(), Some("[String]"));
        assert_eq!(bei("fn f", 0), None); // Schlüsselwort
        assert_eq!(bei("Vec<u8>", 0), None); // Typname selbst: nichts
    }

    #[test]
    fn variablen_und_bereiche() {
        let t = "fn f(v: &[u8], m: HashMap<u8, u8>) {\n    let s = String::new();\n    let w = vec![1];\n    { let v = 5u8; /*A*/ }\n    /*B*/\n}\nfn g() { /*C*/ }\n";
        assert_eq!(eins(t, "/*A*/", "v").as_deref(), Some("u8"));
        assert_eq!(eins(t, "/*B*/", "v").as_deref(), Some("[]"));
        assert_eq!(eins(t, "/*B*/", "s").as_deref(), Some("String"));
        assert_eq!(eins(t, "/*B*/", "w").as_deref(), Some("Vec"));
        assert_eq!(eins(t, "/*C*/", "v"), None, "andere Funktion");
        // HashMap ohne `use`: nicht sicher, woher es kommt
        assert_eq!(eins(t, "/*B*/", "m"), None);
        let mit_use = format!("use std::collections::HashMap;\n{t}");
        assert_eq!(eins(&mit_use, "/*B*/", "m").as_deref(), Some("HashMap"));
    }

    #[test]
    fn unklares_verdeckt() {
        // `if let`, `for`, `match`, Closures und Muster binden neu: dann der neue Typ oder unbekannt, nie der äußere
        let t = "fn f(x: Vec<u8>, o: Option<u8>, w: Wer) {\n    if let Some(x) = w { /*A*/ }\n    for x in w { /*B*/ }\n    match w { Some(x) => { /*C*/ } None => {} }\n    let c = |x| { /*D*/ };\n    let (x, y) = w;\n    /*E*/\n}\n";
        for m in ["/*A*/", "/*B*/", "/*C*/", "/*D*/", "/*E*/"] {
            assert_eq!(eins(t, m, "x"), None, "{m}");
        }
        assert_eq!(eins("fn f(x: Vec<u8>) {\n    let x = x.len();\n    /*A*/\n}\n", "/*A*/", "x").as_deref(), Some("usize"));
        // in `let x = x…` gilt rechts noch das alte x
        assert_eq!(eins("fn f(x: Vec<u8>) {\n    let x = x /*A*/ .len();\n}\n", "/*A*/", "x").as_deref(), Some("Vec"));
    }

    #[test]
    fn generika_und_fremde_namen() {
        assert_eq!(eins("fn f<T>(v: T) { /*A*/ }", "/*A*/", "v"), None);
        assert_eq!(eins("fn f(v: impl Iterator<Item = u8>) { /*A*/ }", "/*A*/", "v").as_deref(), Some("Iterator"));
        assert_eq!(eins("fn f(v: impl Iterator<Item = u8> + Clone) { /*A*/ }", "/*A*/", "v"), None);
        // eigener Typ heißt wie ein std-Typ
        assert_eq!(eins("struct Vec;\nfn f(v: Vec) { /*A*/ }", "/*A*/", "v").as_deref(), Some("crate::Vec"));
        assert_eq!(typ_bei(&[("src/a.rs", "fn f(v: Vec<u8>) { /*A*/ }"), ("src/b.rs", "pub struct Vec;")], "/*A*/", "v"), None);
        // fremde Crate per Glob: kann alles verdecken
        assert_eq!(eins("use bevy::prelude::*;\nfn f(v: Vec<u8>) { /*A*/ }", "/*A*/", "v"), None);
        assert_eq!(eins("use std::collections::HashMap as Karte;\nfn f(v: Karte<u8, u8>) { /*A*/ }", "/*A*/", "v").as_deref(), Some("HashMap"));
        assert_eq!(eins("use indexmap::IndexMap as HashMap;\nfn f(v: HashMap<u8, u8>) { /*A*/ }", "/*A*/", "v").as_deref(), Some("ext:indexmap::IndexMap"));
        // umbenannter Re-Export in einer anderen Datei
        let t = [("src/a.rs", "use crate::HashMap;\nfn f(v: HashMap<u8, u8>) { /*A*/ }"), ("src/lib.rs", "pub use indexmap::IndexMap as HashMap;")];
        assert_ne!(typ_bei(&t, "/*A*/", "v").as_deref(), Some("HashMap"));
    }

    #[test]
    fn felder_methoden_funktionen() {
        let typen = "pub struct Rl {\n    pub history: VecDeque<u8>,\n    namen: Vec<String>,\n}\nimpl Rl {\n    pub fn neu() -> Self { todo!() }\n    fn liste(&self) -> &[u8] { /*S*/ todo!() }\n}\nuse std::collections::VecDeque;\n";
        let haupt = "use crate::rl::Rl;\nfn f(rl: &Rl) {\n    let a = Rl::neu();\n    let b = rl.liste();\n    let c = devices();\n    /*A*/\n}\nfn devices() -> Vec<(String, u8)> {\n    Vec::new()\n}\n";
        let t: Vec<(String, String)> = [("src/main.rs", haupt), ("src/rl.rs", typen)].iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
        let p = Projekt::neu(&t);
        let a = haupt.find("/*A*/").unwrap();
        let kopf = |n: &str| p.typ_von("src/main.rs", n, a).map(|t| t.kopf);
        assert_eq!(kopf("a").as_deref(), Some("crate::Rl"));
        assert_eq!(kopf("b").as_deref(), Some("[]"));
        assert_eq!(kopf("c").as_deref(), Some("Vec"));
        // Ausdruck vor einer Stelle: `rl.history` in `rl.history.iter()`
        let zeile = "use crate::rl::Rl;\nfn g(rl: &Rl) {\n    let n = rl.history.iter().count();\n}\n";
        let t2: Vec<(String, String)> = [("src/g.rs", zeile), ("src/rl.rs", typen)].iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
        let p2 = Projekt::neu(&t2);
        assert_eq!(p2.typ_vor("src/g.rs", zeile.find(".iter").unwrap()).map(|t| t.kopf).as_deref(), Some("VecDeque"));
        assert_eq!(p2.typ_vor("src/g.rs", zeile.find(".count").unwrap()).map(|t| t.kopf).as_deref(), Some("Iterator"));
        // self in Methoden
        assert_eq!(p.typ_von("src/rl.rs", "self", typen.find("/*S*/").unwrap()).map(|t| t.kopf).as_deref(), Some("crate::Rl"));
    }

    #[test]
    fn rueckgaben_von_methoden() {
        let t = "fn f(v: Vec<u8>, s: &str, o: Option<u8>) {\n    let a = 5;\n    let b = 2.5;\n    x;\n}\n";
        let p = Projekt::neu(&[("m.rs".into(), t.into())]);
        let vor = |ausdruck: &str| {
            let text = t.replace("    x;", &format!("    {ausdruck};"));
            let p = Projekt::neu(&[("m.rs".into(), text.clone())]);
            p.typ_vor("m.rs", text.find(&format!("{ausdruck};")).unwrap() + ausdruck.len()).map(|t| t.kopf)
        };
        assert_eq!(vor("v.iter().filter(f)").as_deref(), Some("Iterator"));
        assert_eq!(vor("v.get(0)").as_deref(), Some("Option"));
        assert_eq!(vor("s.trim()").as_deref(), Some("str"));
        assert_eq!(vor("s.chars().rev()").as_deref(), Some("Iterator"));
        assert_eq!(vor("o.map(f)").as_deref(), Some("Option"));
        assert_eq!(vor("v.iter().collect()"), None);
        assert_eq!(p.typ_von("m.rs", "a", t.find("x;").unwrap()).map(|t| t.kopf).as_deref(), Some("{ganz}"));
        assert_eq!(p.typ_von("m.rs", "b", t.find("x;").unwrap()).map(|t| t.kopf).as_deref(), Some("{komma}"));
    }

    #[test]
    fn muster_und_elemente() {
        let t = "use std::collections::HashMap;\nfn f(v: Vec<u8>, o: Option<String>, m: HashMap<String, Vec<u8>>, r: Result<u8, String>) {\n    if let Some(x) = o { /*A*/ }\n    for x in &v { /*B*/ }\n    for (k, w) in &m { /*C*/ }\n    for (i, x) in v.iter().enumerate() { /*D*/ }\n    match r { Ok(x) => { /*E*/ } Err(e) => { /*F*/ } }\n    let (a, b) = (1, \"s\");\n    let c = v.iter().map(|x| x /*G*/ + 1);\n    let Some(z) = o.as_ref() else { return };\n    for i in 0..v.len() { /*H*/ }\n    let n = v[0];\n    let s = &v[1..];\n    let q = m.get(\"a\").unwrap();\n    /*I*/\n}\n";
        assert_eq!(eins(t, "/*A*/", "x").as_deref(), Some("String"));
        assert_eq!(eins(t, "/*B*/", "x").as_deref(), Some("u8"));
        assert_eq!(eins(t, "/*C*/", "k").as_deref(), Some("String"));
        assert_eq!(eins(t, "/*C*/", "w").as_deref(), Some("Vec"));
        assert_eq!(eins(t, "/*D*/", "i").as_deref(), Some("usize"));
        assert_eq!(eins(t, "/*D*/", "x").as_deref(), Some("u8"));
        assert_eq!(eins(t, "/*E*/", "x").as_deref(), Some("u8"));
        assert_eq!(eins(t, "/*F*/", "e").as_deref(), Some("String"));
        assert_eq!(eins(t, "/*G*/", "x").as_deref(), Some("u8"));
        assert_eq!(eins(t, "/*H*/", "i").as_deref(), Some("usize"));
        assert_eq!(eins(t, "/*I*/", "a").as_deref(), Some("{ganz}"));
        assert_eq!(eins(t, "/*I*/", "b").as_deref(), Some("str"));
        assert_eq!(eins(t, "/*I*/", "z").as_deref(), Some("String"));
        assert_eq!(eins(t, "/*I*/", "n").as_deref(), Some("u8"));
        assert_eq!(eins(t, "/*I*/", "s").as_deref(), Some("[]"));
        assert_eq!(eins(t, "/*I*/", "q").as_deref(), Some("Vec"));
    }

    #[test]
    fn eigene_typen_ueber_module() {
        let a = "use crate::b::Baum;\nmod b;\nfn f(x: Baum, y: b::Baum) { /*A*/ }\n";
        let b = "pub struct Baum(Vec<u8>);\nimpl Baum {\n    fn n(&self) -> usize { self.0.len() }\n}\n";
        assert_eq!(typ_bei(&[("src/main.rs", a), ("src/b.rs", b)], "/*A*/", "x").as_deref(), Some("crate::Baum"));
        assert_eq!(typ_bei(&[("src/main.rs", a), ("src/b.rs", b)], "/*A*/", "y").as_deref(), Some("crate::Baum"));
        // umbenannt oder von außen importiert: nicht sicher
        let c = "use crate::b::Baum as Wald;\nfn f(x: Wald) { /*A*/ }\n";
        assert_eq!(typ_bei(&[("src/c.rs", c), ("src/b.rs", b)], "/*A*/", "x").as_deref(), Some("crate::Baum"));
        let d = "use std::io::*;\nfn f(x: Baum) { /*A*/ }\n";
        assert_eq!(typ_bei(&[("src/d.rs", d), ("src/b.rs", b)], "/*A*/", "x"), None);
        // gleicher Name in zwei Modulen: der Pfad entscheidet, in der eigenen Datei gilt der eigene
        let x = "pub struct Iter { pub n: u8 }\n";
        let y = "pub struct Iter { pub n: String }\nfn g(i: Iter) { /*Y*/ }\n";
        let m = "use crate::x::Iter;\nuse ParserArt::*;\nmod x;\nmod y;\nenum ParserArt { A }\nfn f(i: Iter, j: y::Iter) { let a = i.n; let b = j.n; /*M*/ }\n";
        let alle = [("src/main.rs", m), ("src/x.rs", x), ("src/y.rs", y)];
        assert_eq!(typ_bei(&alle, "/*M*/", "a").as_deref(), Some("u8"));
        assert_eq!(typ_bei(&alle, "/*M*/", "b").as_deref(), Some("String"));
        assert_eq!(typ_bei(&[("src/y.rs", y), ("src/x.rs", x)], "/*Y*/", "i").as_deref(), Some("crate::Iter#0"));
        // je nach `cfg` importiert oder selbst definiert: unklar
        let w = "cfg_select! {\n    unix => { use super::statx::Stat; }\n    _ => { type Stat = u32; }\n}\nstruct M { stat: Stat }\nfn f(m: M) { let g = m.stat; /*W*/ }\n";
        assert_eq!(typ_bei(&[("src/a/common.rs", w), ("src/a/statx.rs", "pub struct Stat { pub n: u64 }\n")], "/*W*/", "g"), None);
        // Feld mit `#[cfg]` doppelt, `let` mit `#[cfg]`
        let c = "struct S {\n    #[cfg(unix)]\n    n: u8,\n    #[cfg(windows)]\n    n: u16,\n}\nfn f(s: S) {\n    let a = s.n;\n    #[cfg(unix)]\n    let b: u8 = 1;\n    /*C*/\n}\n";
        assert_eq!(eins(c, "/*C*/", "a"), None);
        assert_eq!(eins(c, "/*C*/", "b"), None);
        // Tupel-Feld
        let p = Projekt::neu(&[("src/b.rs".into(), b.into())]);
        assert_eq!(p.typ_vor("src/b.rs", b.find(".len").unwrap()).map(|t| t.kopf).as_deref(), Some("Vec"));
    }

    #[test]
    fn eigene_enums_und_structs() {
        let t = "enum Ast {\n    Liste(Vec<Ast>),\n    Name { text: String, n: u8 },\n    Leer,\n}\nstruct P { x: f64, y: f64 }\nimpl Ast {\n    fn f(&mut self, p: P) {\n        match self {\n            Ast::Liste(ref mut v) => { /*A*/ }\n            Self::Name { text, n: k } => { /*B*/ }\n            _ => {}\n        }\n        let P { x, .. } = p;\n        let e = Ast::Leer;\n        let l = Ast::Liste(Vec::new());\n        /*C*/\n    }\n}\n";
        assert_eq!(eins(t, "/*A*/", "v").as_deref(), Some("Vec"));
        assert_eq!(eins(t, "/*B*/", "text").as_deref(), Some("String"));
        assert_eq!(eins(t, "/*B*/", "k").as_deref(), Some("u8"));
        assert_eq!(eins(t, "/*C*/", "x").as_deref(), Some("f64"));
        assert_eq!(eins(t, "/*C*/", "e").as_deref(), Some("crate::Ast"));
        assert_eq!(eins(t, "/*C*/", "l").as_deref(), Some("crate::Ast"));
    }

    #[test]
    fn rechnungen_und_casts() {
        let t = "fn f(a: u32, b: f64, s: String) {\n    let c = a * 2 + 1;\n    let d = a as f64 / b;\n    let e = a == 3;\n    let g = -b;\n    let h = s + \"x\";\n    let i = a + b;\n    let j = a << 2;\n    let k = (a, b).1;\n    let l = a.pow(2).checked_add(1)?;\n    /*A*/\n}\n";
        for (n, k) in [("c", Some("u32")), ("d", Some("f64")), ("e", Some("bool")), ("g", Some("f64")), ("h", Some("String")), ("i", None), ("j", None), ("k", Some("f64")), ("l", Some("u32"))] {
            assert_eq!(eins(t, "/*A*/", n).as_deref(), k, "{n}");
        }
    }

    #[test]
    fn lokale_funktion_und_makro() {
        // lokale Funktion sieht die äußeren Variablen nicht
        assert_eq!(eins("fn f(v: Vec<u8>) {\n    fn g() { /*A*/ }\n}\n", "/*A*/", "v"), None);
        // eigenes Makro mit `let` kann `v` neu binden
        let t = "macro_rules! neu { ($n:ident) => { let $n = 1; } }\nfn f(v: Vec<u8>) {\n    neu!(v);\n    /*A*/\n}\n";
        assert_eq!(eins(t, "/*A*/", "v"), None);
        // `vec!` selbst definiert: kein sicherer Vec mehr
        assert_eq!(eins("macro_rules! vec { () => { 1 } }\nfn f() {\n    let v = vec![];\n    /*A*/\n}\n", "/*A*/", "v"), None);
    }
}
