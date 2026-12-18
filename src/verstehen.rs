//! Eigener Code-Versteher: liest Rust-Code ohne Compiler und ohne fremde Crates.
//! Grundsatz: Ein Typ kommt nur heraus, wenn er sicher feststeht. Sonst `None`, und wer fragt, schweigt.
//!
//! Sichere Quellen: geschriebene Typen (`x: Vec<u8>`, Parameter, Struct-Felder, Rückgabetypen),
//! eindeutige Ausdrücke (`Vec::new()`, `vec![]`, `"text"`, `format!`, `String::from`), eigene Funktionen
//! mit eindeutigem Namen. Jede Bindung, deren Typ unklar ist, verdeckt trotzdem gleichnamige äußere
//! Variablen, damit nie der Typ einer anderen Variable herauskommt.

use std::collections::{HashMap, HashSet};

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

/// Ein sicher bekannter Typ. `kopf`: was er ist (`Vec`, `HashMap`, `[]` für Slice/Array, `str`, `u8`,
/// `crate::Baum` für eigene Typen, `ext:…` für fremde Crates). `text`: wie er geschrieben steht.
#[derive(Clone, Debug, PartialEq)]
pub struct Typ {
    pub kopf: String,
    pub text: String,
    /// bei `Box<T>`, `Rc<T>`, `Arc<T>`: T, wenn sicher bekannt (Methoden gehen da durch)
    pub innen: Option<Box<Typ>>,
}

impl Typ {
    fn neu(kopf: &str, text: &str) -> Typ {
        Typ { kopf: kopf.to_owned(), text: text.to_owned(), innen: None }
    }

    /// Der Typ selbst und alles, wohin Methodenaufrufe durchgereicht werden: `Arc<Vec<u8>>` → Arc, Vec
    pub fn mit_deref(&self) -> Vec<&Typ> {
        let mut out = vec![self];
        while let Some(i) = out.last().and_then(|t| t.innen.as_deref()) {
            out.push(i);
        }
        out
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
const SCHLUESSEL: [&str; 20] = ["mut", "ref", "box", "if", "in", "_", "true", "false", "let", "else", "match", "as", "move", "return", "where", "for", "while", "loop", "fn", "dyn"];

struct Datei {
    text: String,
    toks: Vec<Tok>,
    paar: Vec<usize>,
    importe: Vec<(String, String)>,
    globs: Vec<String>,
    eigene: HashSet<String>,
    bind: Vec<Bindung>,
    fns: Vec<FnBereich>,
    /// `const`/`static` der Datei mit eindeutigem Namen und sicherem Typ
    konst: HashMap<String, Typ>,
}

impl Datei {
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
    block: Option<usize>,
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
}

struct StructDef {
    datei: usize,
    gen: Vec<String>,
    felder: Vec<(String, usize, usize)>,
}

/// Das ganze Projekt verstanden: alle Dateien mit ihren Variablen und Typen
pub struct Projekt {
    dateien: Vec<Datei>,
    pfade: Vec<String>,
    defs: HashMap<String, usize>,
    structs: HashMap<String, Vec<StructDef>>,
    fns: Vec<FnDef>,
    bloecke: Vec<Block>,
    makros: HashMap<String, bool>,
}

impl Projekt {
    /// `texte`: (Pfad, Inhalt) aller .rs-Dateien
    pub fn neu(texte: &[(String, String)]) -> Projekt {
        let mut p = Projekt { dateien: Vec::new(), pfade: Vec::new(), defs: HashMap::new(), structs: HashMap::new(), fns: Vec::new(), bloecke: Vec::new(), makros: HashMap::new() };
        for (pfad, text) in texte {
            let toks = lexen(text);
            let paar = paare(text, &toks);
            p.pfade.push(pfad.clone());
            p.dateien.push(Datei { text: text.clone(), toks, paar, importe: Vec::new(), globs: Vec::new(), eigene: HashSet::new(), bind: Vec::new(), fns: Vec::new(), konst: HashMap::new() });
        }
        for d in 0..p.dateien.len() {
            p.sammeln(d);
        }
        // eine Funktion in einem anderen Funktionsrumpf ist lokal und zählt nicht als Projekt-Funktion
        let ruempfe: Vec<(usize, usize, usize)> = p.fns.iter().filter_map(|f| f.rumpf.map(|r| (f.datei, r.0, r.1))).collect();
        for f in &mut p.fns {
            f.lokal = ruempfe.iter().any(|&(d, a, b)| d == f.datei && a < f.fn_k && f.fn_k < b);
        }
        for d in 0..p.dateien.len() {
            let konst = p.konstanten(d);
            p.dateien[d].konst = konst;
            let (bind, fns) = p.binden(d);
            p.dateien[d].bind = bind;
            p.dateien[d].fns = fns;
        }
        p
    }

    fn datei(&self, pfad: &str) -> Option<usize> {
        self.pfade.iter().position(|p| p == pfad)
    }

    /// Typ der Variable `name`, wie sie an Stelle `byte` gilt
    pub fn typ_von(&self, pfad: &str, name: &str, byte: usize) -> Option<Typ> {
        let d = self.datei(pfad)?;
        let f = &self.dateien[d];
        sicht_typ_von(&f.bind, &f.fns, &f.konst, name, byte)
    }

    /// Typ des Ausdrucks, der direkt vor `byte` endet: `self.liste` in `self.liste.iter()`, wenn `byte` auf dem `.` steht
    pub fn typ_vor(&self, pfad: &str, byte: usize) -> Option<Typ> {
        let d = self.datei(pfad)?;
        let f = &self.dateien[d];
        let j = f.toks.iter().rposition(|t| t.bis <= byte)?;
        let mut k = j;
        loop {
            if f.s(k) == ")" {
                let o = f.paar[k];
                if o == usize::MAX || o == 0 || !f.wort(o - 1) {
                    return None;
                }
                k = o - 1;
            } else if !(f.wort(k) || f.toks[k].art == Art::Text) {
                return None;
            }
            if k >= 2 && matches!(f.s(k - 1), "." | "::") {
                k -= 2;
                continue;
            }
            break;
        }
        let sicht = Sicht { p: self, d, bind: &f.bind, fns: &f.fns, konst: &f.konst };
        sicht.kette(k, j + 1)
    }

    // ---------- Sammeln: Importe, Typen, Funktionen, Blöcke ----------

    fn sammeln(&mut self, d: usize) {
        let f = &self.dateien[d];
        let n = f.toks.len();
        let (mut importe, mut globs, mut eigene) = (Vec::new(), Vec::new(), HashSet::new());
        let mut defs: Vec<String> = Vec::new();
        let mut structs: Vec<(String, StructDef)> = Vec::new();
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
                    eigene.insert(name.clone());
                    if s == "struct" {
                        if let Some(sd) = struct_felder(f, d, k + 2) {
                            structs.push((name, sd));
                        }
                    }
                    if s == "trait" {
                        if let Some(o) = f.finde(k + 2, n, &["{", ";"], true).filter(|&o| f.s(o) == "{") {
                            bloecke.push(Block { datei: d, von: o, bis: f.paar[o], selbst: None, gen: f.generika(k + 2), trait_def: true });
                        }
                    }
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
                        bloecke.push(Block { datei: d, von: o, bis: f.paar[o], selbst: Some((typ_start, ende)), gen, trait_def: false });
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
        let basis = self.bloecke.len();
        for mut fd in fns {
            fd.block = bloecke.iter().enumerate().filter(|(_, b)| b.von < fd.fn_k && fd.fn_k < b.bis).max_by_key(|(_, b)| b.von).map(|(i, _)| basis + i);
            self.fns.push(fd);
        }
        self.bloecke.extend(bloecke);
        for name in defs {
            *self.defs.entry(name).or_default() += 1;
        }
        for (name, sd) in structs {
            self.structs.entry(name).or_default().push(sd);
        }
        for (name, let_drin) in makros {
            let e = self.makros.entry(name).or_default();
            *e |= let_drin;
        }
        let f = &mut self.dateien[d];
        f.importe = importe;
        f.globs = globs;
        f.eigene = eigene;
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
        if f.globs.iter().any(|g| !["std", "core", "alloc", "crate", "self", "super"].contains(&g.split("::").next().unwrap_or(""))) {
            return None;
        }
        if eigen > 0 {
            // im Projekt definiert: nur eindeutig, und nicht verwechselbar mit einem Prelude-Typ
            return (eigen == 1 && !self.irgendwo_importiert(x) && (!PRELUDE.contains(&x) || f.eigene.contains(x))).then(|| format!("crate::{x}"));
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

    fn irgendwo_importiert(&self, x: &str) -> bool {
        self.dateien.iter().any(|f| f.importe.iter().any(|(n, _)| n == x))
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
        for (d, f) in self.dateien.iter().enumerate() {
            for (n, p) in &f.importe {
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
            "crate" | "self" | "super" => self.projekt_typ(letzt),
            erst => {
                let f = &self.dateien[d];
                let pfade: Vec<&str> = f.importe.iter().filter(|(n, _)| n == erst).map(|(_, p)| p.as_str()).collect();
                match pfade.as_slice() {
                    [p] if !p.starts_with(&format!("{erst}::")) && *p != erst => {
                        let mut voll: Vec<&str> = p.split("::").collect();
                        voll.extend_from_slice(&seg[1..]);
                        self.kopf_von_pfad(d, &voll)
                    }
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
            "[" if f.paar[k] == bis - 1 => return Some(Typ { kopf: "[]".into(), text, innen: None }),
            "Self" if k + 1 == bis => return selbst.cloned(),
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
        // `Box<T>`, `Rc<T>`, `Arc<T>`: T merken, wenn es genau ein Argument ist
        let innen = generika
            .filter(|&(a, b)| matches!(kopf.as_str(), "Box" | "Rc" | "Arc") && f.finde(a, b, &[","], true).is_none())
            .and_then(|(a, b)| self.typ_aus(d, a, b, gen, selbst))
            .map(Box::new);
        Some(Typ { kopf, text, innen })
    }

    /// Hat der eigene Typ (`crate::X`) genau eine Methode `name` im Projekt?
    pub fn hat_methode(&self, typ: &Typ, name: &str) -> bool {
        typ.kopf.starts_with("crate::") && self.eigene_methode(typ, name).is_some()
    }

    /// `Self` eines Blocks
    fn block_selbst(&self, b: usize) -> Option<Typ> {
        let bl = &self.bloecke[b];
        let (von, bis) = bl.selbst?;
        self.typ_aus(bl.datei, von, bis, &bl.gen, None)
    }

    /// Rückgabetyp einer Funktion
    fn rueckgabe(&self, fd: &FnDef) -> Option<Typ> {
        let (von, bis) = fd.ret?;
        let mut gen = fd.gen.clone();
        let mut selbst = None;
        if let Some(b) = fd.block {
            gen.extend(self.bloecke[b].gen.iter().cloned());
            selbst = self.block_selbst(b);
        }
        self.typ_aus(fd.datei, von, bis, &gen, selbst.as_ref())
    }

    /// Freie Funktion `name` im Projekt, wenn eindeutig und nicht von außen importiert
    fn freie_fn(&self, d: usize, name: &str) -> Option<Typ> {
        if self.dateien[d].importe.iter().any(|(n, _)| n == name) {
            return None;
        }
        let alle: Vec<&FnDef> = self.fns.iter().filter(|f| f.name == name && (f.block.is_none() || f.lokal)).collect();
        match alle.as_slice() {
            [f] if !f.lokal => self.rueckgabe(f),
            _ => None,
        }
    }

    /// Methode oder zugehörige Funktion `name` eines eigenen Typs (`crate::X`)
    fn eigene_methode(&self, typ: &Typ, name: &str) -> Option<Typ> {
        let passend: Vec<&FnDef> = self
            .fns
            .iter()
            .filter(|f| f.name == name && !f.lokal)
            .filter(|f| f.block.is_some_and(|b| !self.bloecke[b].trait_def && self.block_selbst(b).is_some_and(|s| s.kopf == typ.kopf)))
            .collect();
        match passend.as_slice() {
            [f] => self.rueckgabe(f),
            _ => None,
        }
    }

    /// Feld `name` eines eigenen Structs
    fn feld(&self, typ: &Typ, name: &str) -> Option<Typ> {
        let s = typ.kopf.strip_prefix("crate::")?;
        let [sd] = self.structs.get(s)?.as_slice() else { return None };
        let &(_, von, bis) = sd.felder.iter().find(|(n, _, _)| n == name)?;
        self.typ_aus(sd.datei, von, bis, &sd.gen, None)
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
            let im_block = self.bloecke.iter().any(|b| b.datei == d && b.von < k && k < b.bis);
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
        let mut defs: Vec<&FnDef> = self.fns.iter().filter(|x| x.datei == d && x.rumpf.is_some()).collect();
        defs.sort_by_key(|x| x.fn_k);
        for fd in defs {
            let (auf, zu) = fd.rumpf.unwrap_or_default();
            let mut gen = fd.gen.clone();
            let mut selbst = None;
            if let Some(b) = fd.block {
                gen.extend(self.bloecke[b].gen.iter().cloned());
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
                    bind.push(Bindung { name: "self".into(), typ: t, von: rv, bis: rb });
                } else {
                    let einfach = einzelner_name(f, j, muster_ende);
                    for x in namen {
                        let t = if einfach.is_some() { typ(selbst.as_ref()) } else { None };
                        bind.push(Bindung { name: f.s(x).to_owned(), typ: t, von: rv, bis: rb });
                    }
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
            let sicht = Sicht { p: self, d, bind: &bind[..], fns: bereiche, konst: &f.konst };
            let mut neu: Vec<Bindung> = Vec::new();
            match s {
                "let" if !matches!(vorher, "if" | "while" | "&&") => {
                    let ende = f.finde(k + 1, zu, &[";"], false).unwrap_or(zu);
                    let muster_ende = f.finde(k + 1, ende, &[":", "="], false).unwrap_or(ende);
                    let gleich = f.finde(muster_ende, ende, &["="], true);
                    let typ = if f.s(muster_ende) == ":" {
                        self.typ_aus(d, muster_ende + 1, gleich.unwrap_or(ende), gen, selbst)
                    } else {
                        gleich.and_then(|g| sicht.ausdruck(g + 1, ende))
                    };
                    let von = f.toks[ende.min(zu)].bis;
                    let bis = schluss(&offen);
                    if einzelner_name(f, k + 1, muster_ende).is_some() {
                        for x in muster_namen(f, k + 1, muster_ende) {
                            neu.push(Bindung { name: x, typ: typ.clone(), von, bis });
                        }
                    } else {
                        for x in muster_namen(f, k + 1, muster_ende) {
                            neu.push(Bindung { name: x, typ: None, von, bis });
                        }
                    }
                }
                // `if let` / `while let`: gilt im Block danach
                "let" => {
                    let gleich = f.finde(k + 1, zu, &["="], false).unwrap_or(zu);
                    let block = f.finde(gleich, zu, &["{"], false).map_or(zu, |b| f.paar[b]);
                    for x in muster_namen(f, k + 1, gleich) {
                        neu.push(Bindung { name: x, typ: None, von: f.toks[k].von, bis: f.toks[block.min(zu)].bis });
                    }
                }
                "for" if f.s(k + 1) != "<" => {
                    if let Some(in_k) = f.finde(k + 1, zu, &["in"], false) {
                        let block = f.finde(in_k, zu, &["{"], false).map_or(zu, |b| f.paar[b]);
                        for x in muster_namen(f, k + 1, in_k) {
                            neu.push(Bindung { name: x, typ: None, von: f.toks[k].von, bis: f.toks[block.min(zu)].bis });
                        }
                    }
                }
                "match" => {
                    if let Some(o) = f.finde(k + 1, zu, &["{"], false) {
                        let c = f.paar[o];
                        let mut a = o + 1;
                        while a < c {
                            let Some(pfeil) = f.finde(a, c, &["=>"], false) else { break };
                            let muster_ende = f.finde(a, pfeil, &["if"], false).unwrap_or(pfeil);
                            let arm_ende = if f.s(pfeil + 1) == "{" { f.paar[pfeil + 1] } else { f.finde(pfeil + 1, c, &[","], false).unwrap_or(c) };
                            for x in muster_namen(f, a, muster_ende) {
                                neu.push(Bindung { name: x, typ: None, von: f.toks[a].von, bis: f.toks[arm_ende.min(c)].bis });
                            }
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
                        let rumpf_ende = if f.s(ende + 1) == "{" { f.toks[f.paar[ende + 1]].bis } else { schluss(&offen) };
                        let mut j = k + 1;
                        while j < ende {
                            let e = f.finde(j, ende, &[","], true).unwrap_or(ende);
                            let doppel = f.finde(j, e, &[":"], true);
                            let muster_ende = doppel.unwrap_or(e);
                            let typ = doppel.filter(|_| einzelner_name(f, j, muster_ende).is_some()).and_then(|c| self.typ_aus(d, c + 1, e, gen, selbst));
                            for x in muster_namen(f, j, muster_ende) {
                                neu.push(Bindung { name: x, typ: typ.clone(), von: f.toks[k].von, bis: rumpf_ende });
                            }
                            j = e + 1;
                        }
                    }
                }
                // eigene Makros, die `let` enthalten, können übergebene Namen neu binden
                _ if f.wort(k) && f.s(k + 1) == "!" && self.makros.get(s).copied().unwrap_or(false) => {
                    if let Some(e) = f.paar.get(k + 2).copied().filter(|&e| e != usize::MAX) {
                        for x in muster_namen(f, k + 3, e) {
                            neu.push(Bindung { name: x, typ: None, von: f.toks[e].bis, bis: schluss(&offen) });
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
    (von..bis)
        .filter(|&x| f.wort(x) && !SCHLUESSEL.contains(&f.s(x)))
        .filter(|&x| !matches!(f.s(x + 1), "(" | "{" | "::" | "!") && (x == 0 || !matches!(f.s(x - 1), "::" | ".")))
        .map(|x| f.s(x).to_owned())
        .collect()
}

fn sicht_typ_von(bind: &[Bindung], fns: &[FnBereich], konst: &HashMap<String, Typ>, name: &str, byte: usize) -> Option<Typ> {
    let fn_start = fns.iter().filter(|b| b.von <= byte && byte < b.bis).map(|b| b.von).max()?;
    match bind.iter().filter(|b| b.name == name && b.von <= byte && byte < b.bis && b.von >= fn_start).max_by_key(|b| b.von) {
        Some(b) => b.typ.clone(),
        // keine Variable dieses Namens: Konstante der Datei
        None => konst.get(name).cloned(),
    }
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
    fn ausdruck(&self, mut von: usize, bis: usize) -> Option<Typ> {
        let f = self.f();
        while von < bis && matches!(f.s(von), "&" | "&&" | "mut") {
            von += 1;
        }
        if von >= bis {
            return None;
        }
        let tok = f.toks[von];
        let roh = f.s(von);
        if von + 1 == bis {
            return match tok.art {
                Art::Text if roh.starts_with('"') || roh.starts_with('r') => Some(Typ::neu("str", "&str")),
                Art::Text if roh.starts_with('b') => Some(Typ::neu("[]", "&[u8]")),
                // ohne Endung steht die genaue Breite nicht fest, aber sicher, dass es eine Zahl ist
                Art::Zahl => Some(PRIMITIV.iter().find(|p| roh.ends_with(**p) && !roh.starts_with("0x")).map_or_else(
                    || if !roh.starts_with("0x") && roh.contains(['.', 'e', 'E']) { Typ::neu("{komma}", "f64") } else { Typ::neu("{ganz}", "i32") },
                    |p| Typ::neu(p, p),
                )),
                Art::Wort if roh == "true" || roh == "false" => Some(Typ::neu("bool", "bool")),
                Art::Zeichen if !roh.starts_with('b') => Some(Typ::neu("char", "char")),
                _ => self.kette(von, bis),
            };
        }
        // vec![…], format!(…): nur, wenn das Projekt sie nicht selbst neu definiert
        if f.wort(von) && f.s(von + 1) == "!" && f.paar.get(von + 2) == Some(&(bis - 1)) && !self.p.makros.contains_key(roh) {
            return match roh {
                "vec" => Some(Typ::neu("Vec", "Vec")),
                "format" => Some(Typ::neu("String", "String")),
                _ => None,
            };
        }
        if roh == "[" && f.paar[von] == bis - 1 {
            return Some(Typ::neu("[]", "[]"));
        }
        // Struct-Literal `Name { … }`
        if f.s(bis - 1) == "}" {
            let o = f.paar[bis - 1];
            if o != usize::MAX && o > von && (von..o).all(|x| f.wort(x) || f.s(x) == "::") {
                let (gen, selbst) = self.umfeld(tok.von);
                return self.p.typ_aus(self.d, von, o, &gen, selbst.as_ref());
            }
        }
        self.kette(von, bis)
    }

    /// `a.b.c()`, `f()`, `Typ::new()`, `"x".to_string()`: Kette von links nach rechts, nur sichere Schritte
    fn kette(&self, von: usize, bis: usize) -> Option<Typ> {
        let f = self.f();
        let byte = f.toks[von].von;
        let (gen, selbst) = self.umfeld(byte);
        let mut k = von;
        let mut cur = if f.toks[k].art == Art::Text {
            k += 1;
            Typ::neu("str", "&str")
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
                        if self.bind.iter().any(|b| b.name == name && b.von <= byte && byte < b.bis) {
                            return None;
                        }
                        self.p.freie_fn(self.d, name)?
                    }
                    // `Typ::fn(…)`
                    Some(t) => {
                        let typ = if t == von + 1 && f.s(von) == "Self" { selbst.clone()? } else { self.p.typ_aus(self.d, von, t, &gen, selbst.as_ref())? };
                        if typ.aus_std() {
                            if !(KONSTRUIERBAR.contains(&typ.kopf.as_str()) && matches!(name, "new" | "with_capacity" | "from" | "default")) {
                                return None;
                            }
                            typ
                        } else if typ.kopf.starts_with("crate::") {
                            self.p.eigene_methode(&typ, name)?
                        } else {
                            return None;
                        }
                    }
                };
                k = zu + 1;
                t
            } else if letzt_trenner.is_none() {
                k += 1;
                sicht_typ_von(self.bind, self.fns, self.konst, name, byte)?
            } else {
                return None;
            }
        };
        while k < bis {
            if f.s(k) != "." || !f.wort(k + 1) {
                return None;
            }
            let name = f.s(k + 1);
            if f.s(k + 2) == "(" {
                let zu = f.paar[k + 2];
                if zu == usize::MAX {
                    return None;
                }
                cur = self.methode(&cur, name)?;
                k = zu + 1;
            } else {
                cur = self.p.feld(&cur, name)?;
                k += 2;
            }
        }
        Some(cur)
    }

    /// Rückgabe einer Methode, nur wenn sicher. Für Iteratoren reicht `Iterator`: welcher genau, braucht keine Regel.
    fn methode(&self, typ: &Typ, name: &str) -> Option<Typ> {
        if typ.kopf.starts_with("crate::") {
            return self.p.eigene_methode(typ, name);
        }
        if !typ.aus_std() {
            return None;
        }
        let k = typ.kopf.as_str();
        let sammlung = KONSTRUIERBAR.contains(&k) && k != "String" || k == "[]";
        let text = matches!(k, "str" | "String");
        let t = |kopf: &str| Some(Typ::neu(kopf, kopf));
        match name {
            "clone" => Some(typ.clone()),
            "to_string" => t("String"),
            "to_owned" if text => t("String"),
            "to_lowercase" | "to_uppercase" | "repeat" | "replace" if text => t("String"),
            "as_str" | "trim" | "trim_start" | "trim_end" if text => Some(Typ::neu("str", "&str")),
            "len" if sammlung || text => t("usize"),
            "is_empty" if sammlung || text => t("bool"),
            "iter" | "iter_mut" | "into_iter" | "drain" if sammlung => t("Iterator"),
            "keys" | "values" | "values_mut" | "into_keys" | "into_values" if matches!(k, "HashMap" | "BTreeMap") => t("Iterator"),
            "windows" | "chunks" | "chunks_exact" if matches!(k, "Vec" | "[]") => t("Iterator"),
            "chars" | "bytes" | "char_indices" | "lines" | "split_whitespace" | "split" | "rsplit" | "splitn" | "split_terminator" if text => t("Iterator"),
            "get" | "first" | "last" | "get_mut" if sammlung => t("Option"),
            "pop" if matches!(k, "Vec" | "String") => t("Option"),
            "find" | "strip_prefix" | "strip_suffix" if text => t("Option"),
            "parse" if text => t("Result"),
            _ if k == "Iterator" => match name {
                "map" | "filter" | "filter_map" | "flat_map" | "flatten" | "enumerate" | "skip" | "take" | "rev" | "cloned" | "copied" | "zip" | "chain" | "peekable" | "step_by" | "skip_while" | "take_while" | "inspect" | "map_while" | "fuse" => t("Iterator"),
                "next" | "last" | "nth" | "max" | "min" | "find" | "position" | "max_by_key" | "min_by_key" | "find_map" => t("Option"),
                "count" => t("usize"),
                _ => None,
            },
            "map" | "and_then" | "filter" | "as_ref" | "as_mut" | "cloned" | "copied" | "or" | "take" | "xor" if k == "Option" => t("Option"),
            "ok_or" | "ok_or_else" if k == "Option" => t("Result"),
            "map" | "map_err" | "and_then" | "as_ref" | "as_mut" | "or" if k == "Result" => t("Result"),
            "ok" | "err" if k == "Result" => t("Option"),
            "is_some" | "is_none" if k == "Option" => t("bool"),
            "is_ok" | "is_err" if k == "Result" => t("bool"),
            _ => None,
        }
    }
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
    if f.s(o) != "{" {
        return None;
    }
    let zu = f.paar[o];
    let mut felder = Vec::new();
    let mut j = o + 1;
    while j < zu {
        let ende = f.finde(j, zu, &[","], true).unwrap_or(zu);
        let mut a = j;
        // Attribute und Sichtbarkeit überspringen
        loop {
            if f.s(a) == "#" && f.s(a + 1) == "[" && f.paar[a + 1] != usize::MAX {
                a = f.paar[a + 1] + 1;
            } else if f.s(a) == "pub" {
                a = if f.s(a + 1) == "(" && f.paar[a + 1] != usize::MAX { f.paar[a + 1] + 1 } else { a + 1 };
            } else {
                break;
            }
        }
        if f.wort(a) && f.s(a + 1) == ":" {
            felder.push((f.s(a).to_owned(), a + 2, ende));
        }
        j = ende + 1;
    }
    Some(StructDef { datei: d, gen, felder })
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
        // `if let`, `for`, `match`, Closures und Muster binden neu: dann ist der Typ unbekannt, nie der äußere
        let t = "fn f(x: Vec<u8>, o: Option<u8>) {\n    if let Some(x) = o { /*A*/ }\n    for x in 0..3 { /*B*/ }\n    match o { Some(x) => { /*C*/ } None => {} }\n    let c = |x| { /*D*/ };\n    let (x, y) = (1, 2);\n    /*E*/\n}\n";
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
        assert_eq!(eins("fn f(v: impl Iterator<Item = u8>) { /*A*/ }", "/*A*/", "v"), None);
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
        let haupt = "fn f(rl: &Rl) {\n    let a = Rl::neu();\n    let b = rl.liste();\n    let c = devices();\n    /*A*/\n}\nfn devices() -> Vec<(String, u8)> {\n    Vec::new()\n}\n";
        let t: Vec<(String, String)> = [("src/main.rs", haupt), ("src/rl.rs", typen)].iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
        let p = Projekt::neu(&t);
        let a = haupt.find("/*A*/").unwrap();
        let kopf = |n: &str| p.typ_von("src/main.rs", n, a).map(|t| t.kopf);
        assert_eq!(kopf("a").as_deref(), Some("crate::Rl"));
        assert_eq!(kopf("b").as_deref(), Some("[]"));
        assert_eq!(kopf("c").as_deref(), Some("Vec"));
        // Ausdruck vor einer Stelle: `rl.history` in `rl.history.iter()`
        let zeile = "fn g(rl: &Rl) {\n    let n = rl.history.iter().count();\n}\n";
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
