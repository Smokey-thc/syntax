//! Einen Namen im ganzen Projekt umbenennen. Geändert wird nur, was sicher derselbe Name ist; ist eine Stelle unklar,
//! gibt es eine Begründung statt einer halben Änderung. Kommentare und Strings bleiben, außer `{name}` in Makros.
use super::*;

pub struct Plan {
    pub edits: Vec<crate::backend::Edit>,
    /// Variable in einer Funktion: andere Dateien sind nicht betroffen
    pub lokal: bool,
    pub alt: String,
}

/// Worauf sich ein Name an einer Stelle bezieht
#[derive(Clone, Debug, PartialEq)]
enum Rolle {
    /// Variable: (Datei, von, bis, Muster) ihrer Bindung
    Lokal(usize, usize, usize, (usize, usize)),
    /// Feld oder Methode/Variante/zugehörige Funktion eines Typs; `None`: Typ nicht sicher
    Teil { feld: bool, kopf: Option<String> },
    /// Funktion, Typ, Konstante des Projekts
    Frei,
    /// aus einer Crate, Modul, Makro, Generikum
    Fremd,
}

struct Stelle {
    d: usize,
    k: usize,
    rolle: Rolle,
    /// `S { name }`: der Name ist Variable und zugleich dieses Feld
    kurz: Option<Rolle>,
    def: bool,
}

const RESERVIERT: [&str; 33] = [
    "self", "Self", "super", "crate", "pub", "struct", "enum", "trait", "impl", "use", "mod", "static", "const", "type", "async", "await", "unsafe", "extern", "break", "continue", "abstract", "become", "do", "final", "gen", "macro", "override", "priv", "try", "typeof", "unsized", "virtual", "yield",
];
/// Methoden aus std-Traits: ein eigener Name davon würde still Vorrang bekommen
const TRAIT_METHODEN: [&str; 24] = [
    "clone", "clone_from", "fmt", "eq", "ne", "cmp", "partial_cmp", "lt", "le", "gt", "ge", "max", "min", "hash", "default", "from", "into", "try_from", "try_into", "next", "drop", "deref", "to_string", "to_owned",
];
const STD_DERIVES: [&str; 10] = ["Debug", "Clone", "Copy", "PartialEq", "Eq", "Hash", "PartialOrd", "Ord", "Default", "Error"];
const HARMLOSE_ATTRIBUTE: [&str; 13] = ["inline", "allow", "expect", "warn", "deny", "test", "must_use", "cfg", "doc", "cold", "deprecated", "track_caller", "tokio"];

/// Gehört die Stelle mit dieser Rolle dazu? Err: nicht sicher
type Passt<'a> = Box<dyn Fn(&Stelle, &Rolle) -> Result<bool, &'static str> + 'a>;

/// Für jedes Token die Klammer, in der es steht (`usize::MAX`: keine)
fn eltern(f: &Datei) -> Vec<usize> {
    let mut offen: Vec<usize> = Vec::new();
    (0..f.toks.len())
        .map(|k| {
            let auf = f.toks[k].art == Art::Satz && matches!(f.s(k), "(" | "[" | "{");
            if f.toks[k].art == Art::Satz && matches!(f.s(k), ")" | "]" | "}") {
                offen.pop();
            }
            let o = offen.last().copied().unwrap_or(usize::MAX);
            if auf {
                offen.push(k);
            }
            o
        })
        .collect()
}

/// Attribute vor der Definition, deren Schlüsselwort bei `k` steht: jeweils die Tokens in `#[…]`
fn attribute(f: &Datei, k: usize) -> Vec<(usize, usize)> {
    let mut j = k;
    while j > 0 && (matches!(f.s(j - 1), "pub" | "async" | "unsafe" | "const" | "extern") || f.toks[j - 1].art == Art::Text) {
        j -= 1;
    }
    if j > 1 && f.s(j - 1) == ")" && f.paar[j - 1] != usize::MAX && f.paar[j - 1] > 0 && f.s(f.paar[j - 1] - 1) == "pub" {
        j = f.paar[j - 1] - 1;
    }
    let mut out = Vec::new();
    while j > 1 && f.s(j - 1) == "]" {
        let o = f.paar[j - 1];
        if o == usize::MAX || o == 0 || f.s(o - 1) != "#" {
            break;
        }
        out.push((o + 1, j - 1));
        j = o - 1;
    }
    out
}

impl Projekt {
    /// Benennt den Namen an Stelle `byte` von `pfad` um. `auch_std(name)`: gibt es in std eine Methode, die so heißt?
    pub fn umbenennen(&self, pfad: &str, byte: usize, neu: &str, auch_std: impl Fn(&str) -> bool) -> Result<Plan, &'static str> {
        let d = self.datei(pfad).ok_or("Diese Datei gehört nicht zum Projekt")?;
        let f = &self.dateien[d];
        let k = f.toks.iter().position(|t| t.art == Art::Wort && t.von <= byte && byte < t.bis).or_else(|| f.toks.iter().position(|t| t.art == Art::Wort && t.bis == byte));
        let k = k.ok_or("Setz den Cursor auf einen Namen")?;
        let alt = f.s(k).to_owned();
        let fest = |n: &str| SCHLUESSEL.contains(&n) || RESERVIERT.contains(&n) || PRIMITIV.contains(&n);
        if fest(&alt) || alt == "main" {
            return Err("Dieser Name lässt sich nicht umbenennen");
        }
        let gueltig = neu.chars().next().is_some_and(|z| z.is_alphabetic() || z == '_') && neu.chars().all(|z| z.is_alphanumeric() || z == '_') && neu != "_";
        if !gueltig || fest(neu) {
            return Err("Das ist kein gültiger Name in Rust");
        }
        if neu == alt {
            return Ok(Plan { edits: Vec::new(), lokal: true, alt });
        }
        let stellen = self.stellen(&alt);
        let ziel = stellen.iter().find(|s| s.d == d && s.k == k).ok_or("Setz den Cursor auf einen Namen")?;
        let schon_da = self.stellen(neu);
        let bloss = |r: &Rolle| matches!(r, Rolle::Lokal(..) | Rolle::Frei);
        const VERGEBEN: &str = "Den neuen Namen gibt es hier schon";
        // passt(Rolle): gehört die Stelle dazu?
        let mut lokal = false;
        let passt: Passt = match &ziel.rolle {
            Rolle::Fremd => return Err("Dieser Name kommt nicht aus deinem Projekt"),
            Rolle::Lokal(_, _, _, (0, 0)) => return Err("Diese Variable kommt aus einem Makro"),
            r @ Rolle::Lokal(..) => {
                lokal = true;
                let b = f.toks[k].von;
                let bereich = self.gebunden(d).1.iter().filter(|x| x.von <= b && b < x.bis).max_by_key(|x| x.von).ok_or("Setz den Cursor auf einen Namen")?;
                let drin = |s: &Stelle| s.d == d && bereich.von <= f.toks[s.k].von && f.toks[s.k].von < bereich.bis;
                if schon_da.iter().any(|s| bloss(&s.rolle) && (drin(s) || s.def && s.rolle == Rolle::Frei)) {
                    return Err(VERGEBEN);
                }
                Box::new(move |_, x| Ok(x == r))
            }
            Rolle::Frei => {
                let defs: Vec<&Stelle> = stellen.iter().filter(|s| s.def && s.rolle == Rolle::Frei).collect();
                match defs.as_slice() {
                    [] => return Err("Dieser Name kommt nicht aus deinem Projekt"),
                    [s] => self.attribute_ok(s)?,
                    _ => return Err("Den Namen gibt es mehrmals im Projekt, welcher gemeint ist, steht nicht sicher fest"),
                }
                if PRELUDE.contains(&neu) || schon_da.iter().any(|s| bloss(&s.rolle) || s.rolle == Rolle::Fremd) {
                    return Err(VERGEBEN);
                }
                Box::new(|_, x| Ok(*x == Rolle::Frei))
            }
            Rolle::Teil { feld, kopf } => {
                let feld = *feld;
                let defs: Vec<(&Stelle, Option<&str>)> = stellen
                    .iter()
                    .filter(|s| s.def)
                    .filter_map(|s| match &s.rolle {
                        Rolle::Teil { feld: x, kopf } if *x == feld => Some((s, kopf.as_deref())),
                        _ => None,
                    })
                    .collect();
                let block = |s: &Stelle| self.dateien[s.d].bloecke.iter().filter(|b| b.von < s.k && s.k < b.bis).max_by_key(|b| b.von);
                let trait_defs = defs.iter().filter(|(s, _)| block(s).is_some_and(|b| b.trait_def)).count();
                if !feld && (TRAIT_METHODEN.contains(&neu) || self.fns_mit(neu).any(|x| x.block.is_some_and(|b| self.block(b).trait_def || self.block(b).trait_impl))) {
                    return Err(VERGEBEN);
                }
                for (s, _) in &defs {
                    self.attribute_ok(s)?;
                }
                let gleich = |s: &Stelle, wer: Option<&str>| matches!(&s.rolle, Rolle::Teil { feld: x, kopf } if *x == feld && (wer.is_none() || kopf.as_deref() == wer));
                if trait_defs > 0 {
                    // Methode eines eigenen Traits: Definition, alle `impl` und alle Aufrufe gehören zusammen
                    if trait_defs > 1 || !defs.iter().all(|(s, _)| block(s).is_some_and(|b| b.trait_def || b.trait_impl)) {
                        return Err("Den Namen gibt es mehrmals im Projekt, welcher gemeint ist, steht nicht sicher fest");
                    }
                    if auch_std(&alt) || schon_da.iter().any(|s| gleich(s, None)) {
                        return Err(VERGEBEN);
                    }
                    Box::new(move |_, x| Ok(matches!(x, Rolle::Teil { feld: false, .. })))
                } else {
                    let wer = match kopf {
                        Some(x) => x.clone(),
                        None => {
                            let mut koepfe: Vec<&str> = defs.iter().filter_map(|(_, x)| *x).collect();
                            koepfe.dedup();
                            match koepfe.as_slice() {
                                [x] if !auch_std(&alt) => (*x).to_owned(),
                                [] => return Err("Dieser Name kommt nicht aus deinem Projekt"),
                                _ => return Err("Zu welchem Typ der Name hier gehört, steht nicht sicher fest"),
                            }
                        }
                    };
                    let meine: Vec<&Stelle> = defs.iter().filter(|(_, x)| *x == Some(wer.as_str())).map(|(s, _)| *s).collect();
                    if meine.is_empty() {
                        return Err("Dieser Name kommt nicht aus deinem Projekt");
                    }
                    if meine.iter().any(|s| block(s).is_some_and(|b| b.trait_impl)) {
                        return Err("Die Methode gehört zu einem Trait, der nicht aus deinem Projekt kommt");
                    }
                    if schon_da.iter().any(|s| gleich(s, Some(&wer))) {
                        return Err(VERGEBEN);
                    }
                    // ohne sicheren Typ nur, wenn es den Namen in std nicht auch gibt (`Range` hat die Felder start und end)
                    let eindeutig = defs.len() == 1 && if feld { !matches!(alt.as_str(), "start" | "end") } else { !auch_std(&alt) } && !schon_da.iter().any(|s| matches!(&s.rolle, Rolle::Teil { feld: x, kopf: None } if *x == feld));
                    let frei_def = stellen.iter().any(|s| s.def && s.rolle == Rolle::Frei);
                    Box::new(move |s, x| match x {
                        Rolle::Teil { feld: y, .. } if *y != feld => Ok(false),
                        Rolle::Teil { kopf: Some(y), .. } => Ok(*y == wer),
                        Rolle::Teil { kopf: None, .. } if eindeutig => Ok(true),
                        Rolle::Teil { kopf: None, .. } => Err("An einer anderen Stelle steht nicht sicher fest, ob derselbe Name gemeint ist"),
                        // `use Enum::*` oder `use Enum::Variante`: die Variante steht ohne Typ davor
                        Rolle::Frei if !feld && !frei_def => {
                            let f = &self.dateien[s.d];
                            Ok(f.importe.iter().any(|(n, p)| *n == alt && self.intern(p, n)) || f.globs.iter().any(|g| g.rsplit("::").next().is_some_and(|t| self.enums.contains_key(t))))
                        }
                        _ => Ok(false),
                    })
                }
            }
        };
        let alt = f.s(k);
        let mut edits = Vec::new();
        for s in &stellen {
            let f = &self.dateien[s.d];
            let t = &f.toks[s.k];
            let selbst = passt(s, &s.rolle)?;
            let als_feld = s.kurz.as_ref().map_or(Ok(false), |r| passt(s, r))?;
            if !selbst && !als_feld {
                continue;
            }
            let (mut von, mut text) = (t.von, neu.to_owned());
            if t.art == Art::Text {
                text = platzhalter_ersetzen(f.s(s.k), alt, neu);
            } else if s.kurz.is_some() {
                // `S { mut name }` → `S { name: mut neu }` bzw. `S { neu: mut name }`
                let mut a = s.k;
                while a > 0 && matches!(f.s(a - 1), "ref" | "mut") {
                    a -= 1;
                }
                von = f.toks[a].von;
                let davor = &f.text[von..t.von];
                text = if selbst { format!("{alt}: {davor}{neu}") } else { format!("{neu}: {davor}{alt}") };
            }
            let ort = |b: usize| {
                let start = f.text[..b].rfind('\n').map_or(0, |i| i + 1);
                (f.text[..b].matches('\n').count(), f.text[start..b].chars().count())
            };
            let ((line, col), (end_line, end_col)) = (ort(von), ort(t.bis));
            edits.push(crate::backend::Edit { path: self.pfade[s.d].clone(), line, col, end_line, end_col, text });
        }
        Ok(Plan { edits, lokal, alt: alt.to_owned() })
    }

    /// Alle Stellen im Projekt, an denen `name` im Code steht, mit dem, was er dort bedeutet
    fn stellen(&self, name: &str) -> Vec<Stelle> {
        let mut out = Vec::new();
        for (d, f) in self.dateien.iter().enumerate() {
            if !f.text.contains(name) {
                continue;
            }
            let eltern = eltern(f);
            for k in 0..f.toks.len() {
                if f.toks[k].art == Art::Wort && f.s(k) == name {
                    let (rolle, kurz, def) = self.rolle(d, k, &eltern);
                    out.push(Stelle { d, k, rolle, kurz, def });
                } else if f.toks[k].art == Art::Text && im_makro(f, k, &eltern) && platzhalter_ersetzen(f.s(k), name, "") != f.s(k) {
                    out.push(Stelle { d, k, rolle: self.bloss(d, k, name), kurz: None, def: false });
                }
            }
        }
        out
    }

    fn rolle(&self, d: usize, k: usize, eltern: &[usize]) -> (Rolle, Option<Rolle>, bool) {
        let f = &self.dateien[d];
        let name = f.s(k);
        let vor = |n: usize| if k >= n { f.s(k - n) } else { "" };
        let nach = f.s(k + 1);
        let o = eltern[k];
        let teil = |feld: bool, kopf: Option<String>| Rolle::Teil { feld, kopf };
        // Block, in dem `k` direkt steht: `impl X { const A … }`
        let im_block = |b: &Block| b.von == o;
        if nach == "!" && matches!(f.s(k + 2), "(" | "[" | "{") || vor(1) == "!" && vor(2) == "macro_rules" || vor(1) == "mod" && matches!(vor(2), ";" | "}" | "{" | "pub" | ")" | "") {
            return (Rolle::Fremd, None, true);
        }
        match vor(1) {
            "fn" => {
                let block = f.fns.iter().find(|x| x.fn_k == k - 1).filter(|x| !x.lokal).and_then(|x| x.block);
                return match block {
                    Some(b) => (teil(false, self.block_selbst(b).map(|t| t.kopf)), None, true),
                    None => (Rolle::Frei, None, true),
                };
            }
            "const" if matches!(vor(2), "<" | ",") => return (Rolle::Fremd, None, true),
            "struct" | "enum" | "union" | "trait" | "type" | "const" | "static" if vor(2) != "*" => {
                return match f.bloecke.iter().position(im_block).map(|i| (d, i)) {
                    Some(b) => (teil(false, self.block_selbst(b).map(|t| t.kopf)), None, true),
                    None => (Rolle::Frei, None, true),
                };
            }
            "mut" if vor(2) == "static" => return (Rolle::Frei, None, true),
            "." => {
                let aufruf = nach == "(" || nach == "::" && f.s(k + 2) == "<";
                let typ = self.typ_vor(&self.pfade[d], f.toks[k - 1].von);
                let kopf = typ.as_ref().and_then(|t| {
                    let kette = t.mit_deref();
                    let eigen = kette.iter().find(|t| self.eigene_namen(t).iter().any(|(n, m)| n == name && *m == aufruf));
                    let letzt = kette.last().filter(|t| !matches!(t.kopf.as_str(), "Box" | "Rc" | "Arc"));
                    eigen.or(letzt).map(|t| t.kopf.clone())
                });
                // `rfd::FileDialog::new().name()`: der Typ kommt aus einer Crate, der Name also auch
                // shortcut: `crate::Typ::f(eigenes).name()` zählt auch als fremd; dann meldet cargo check einen Fehler und alles wird zurückgenommen
                if kopf.is_none() && self.beginnt_in_crate(d, k - 2) {
                    return (Rolle::Fremd, None, false);
                }
                return (teil(!aufruf, kopf), None, false);
            }
            _ => {}
        }
        // Felder und Varianten dort, wo sie definiert sind
        let feld_hier = |felder: &[(String, usize, usize)]| felder.iter().any(|&(_, von, _)| von == k + 2 && nach == ":");
        for (n, sd) in self.structs.iter().flat_map(|(n, v)| v.iter().map(move |x| (n, x))) {
            if sd.datei == d && feld_hier(&sd.felder) {
                return (teil(true, Some(self.eigen_kopf(d, n))), None, true);
            }
        }
        for (n, ed) in self.enums.iter().flat_map(|(n, v)| v.iter().map(move |x| (n, x))) {
            if ed.datei != d {
                continue;
            }
            if ed.varianten.iter().any(|(_, v)| matches!(v, Variante::Felder(fs) if feld_hier(fs))) {
                return (teil(true, Some(self.eigen_kopf(d, n))), None, true);
            }
            if o != usize::MAX && ed.auf == o && matches!(vor(1), "{" | "," | "]") {
                return (teil(false, Some(self.eigen_kopf(d, n))), None, true);
            }
        }
        if vor(1) == "::" {
            return (self.im_pfad(d, k), None, false);
        }
        // `S { name: … }` und `S { name }`, als Wert oder Muster
        let kurzform = matches!(nach, "," | "}") && matches!(vor(1), "{" | "," | "ref" | "mut" | "]");
        if o != usize::MAX && f.s(o) == "{" && (nach == ":" && matches!(vor(1), "{" | "," | "]") || kurzform) {
            if let Some(kopf) = self.klammer_von(d, o, nach == ":") {
                if nach == ":" {
                    return (teil(true, kopf), None, false);
                }
                return (self.bloss(d, k, name), Some(teil(true, kopf)), false);
            }
        }
        (self.bloss(d, k, name), None, false)
    }

    /// Beginnt die Kette, die bei `j` endet, mit `Typ::…` aus einer fremden Crate (nicht std)?
    fn beginnt_in_crate(&self, d: usize, j: usize) -> bool {
        let f = &self.dateien[d];
        let Some(a) = f.anfang(j) else { return false };
        let mut e = a;
        while f.s(e + 1) == "::" && f.wort(e + 2) && !f.s(e).starts_with(char::is_uppercase) {
            e += 2;
        }
        f.s(e + 1) == "::" && f.s(e).starts_with(char::is_uppercase) && !PRELUDE.contains(&f.s(a)) && self.herkunft(d, f.s(a)).is_some_and(|h| !matches!(h.as_str(), "crate" | "std" | "core" | "alloc"))
    }

    /// Name ohne Typ oder Punkt davor: Variable, sonst etwas aus dem Projekt
    fn bloss(&self, d: usize, k: usize, name: &str) -> Rolle {
        let f = &self.dateien[d];
        let b = f.toks[k].von;
        if f.toks[k].art == Art::Wort && f.s(k + 1) != "::" || f.toks[k].art == Art::Text {
            let lokal = |x: &Bindung| Rolle::Lokal(d, x.von, x.bis, x.muster);
            if let Some(x) = self.gebunden(d).0.iter().find(|x| x.name == name && x.muster.0 <= b && b < x.muster.1) {
                return lokal(x);
            }
            if let Some(x) = sicht_bindung(&self.gebunden(d).0, &self.gebunden(d).1, name, b) {
                return lokal(x);
            }
        }
        let gen = self.gebunden(d).1.iter().any(|x| x.von <= b && b < x.bis && x.gen.iter().any(|g| g == name));
        let importe: Vec<&String> = f.importe.iter().filter(|(n, _)| n == name).map(|(_, p)| p).collect();
        if gen || importe.iter().any(|p| !self.intern(p, name)) { Rolle::Fremd } else { Rolle::Frei }
    }

    /// `a::b::name`
    fn im_pfad(&self, d: usize, k: usize) -> Rolle {
        let f = &self.dateien[d];
        let teil = |kopf: Option<String>| Rolle::Teil { feld: false, kopf };
        let mut a = k;
        while a >= 2 && f.s(a - 1) == "::" && f.wort(a - 2) {
            a -= 2;
        }
        if a == k || a > 0 && f.s(a - 1) == "::" {
            return teil(None); // `Vec::<u8>::name`, `<T as Trait>::name`
        }
        let davor = f.s(k - 2);
        if davor == "Self" || davor.starts_with(char::is_uppercase) || PRIMITIV.contains(&davor) {
            let sicht = self.sicht(d);
            let (gen, selbst) = sicht.umfeld(f.toks[k].von);
            let typ = if a + 2 == k && davor == "Self" { selbst } else { self.typ_aus(d, a, k - 1, &gen, selbst.as_ref()) };
            return teil(typ.map(|t| t.kopf));
        }
        match self.herkunft(d, f.s(a)).as_deref() {
            Some("crate") | None => Rolle::Frei,
            Some(_) => Rolle::Fremd,
        }
    }

    /// Gehört die `{` bei `o` zu `Typ { … }`? Dann der Typ (`Some(None)`: ein Struct, aber nicht sicher welches).
    fn klammer_von(&self, d: usize, o: usize, doppelpunkt: bool) -> Option<Option<String>> {
        let f = &self.dateien[d];
        if o == 0 || f.fns.iter().any(|x| x.rumpf.is_some_and(|r| r.0 == o)) || f.bloecke.iter().any(|b| b.von == o) {
            return None;
        }
        let mut e = o - 1;
        if f.s(e) == ">" {
            let mut tiefe = 0;
            loop {
                match f.s(e) {
                    ">" => tiefe += 1,
                    "<" => tiefe -= 1,
                    _ => {}
                }
                if tiefe == 0 || e == 0 {
                    break;
                }
                e -= 1;
            }
            e = e.checked_sub(if e > 0 && f.s(e - 1) == "::" { 2 } else { 1 })?;
        }
        if !f.wort(e) || !f.s(e).starts_with(char::is_uppercase) {
            return None;
        }
        let mut a = e;
        while a >= 2 && f.s(a - 1) == "::" && f.wort(a - 2) {
            a -= 2;
        }
        let sicht = self.sicht(d);
        let (gen, selbst) = sicht.umfeld(f.toks[o].von);
        let typ = |a: usize, e: usize| if a + 1 == e && f.s(a) == "Self" { selbst.clone() } else { self.typ_aus(d, a, e, &gen, selbst.as_ref()) };
        // `Enum::Variante { … }` vor `modul::Struct { … }`
        let variante = (e >= a + 2).then(|| typ(a, e - 1)).flatten().filter(|t| self.variante(t, f.s(e)).is_some());
        if let Some(t) = variante.or_else(|| typ(a, e + 1)) {
            return Some(Some(t.kopf));
        }
        // `if a < MAX { name }`: kein Struct
        let rechnung = a > 0 && matches!(f.s(a - 1), "<" | ">" | "==" | "!=" | "<=" | ">=" | "&&" | "||" | "+" | "-" | "*" | "/" | "in" | "if" | "while" | "match" | "..");
        (doppelpunkt || !rechnung).then_some(None)
    }

    /// Steckt der Name in etwas, das der Compiler nicht prüft (JSON-Feld, Befehlsname)?
    fn attribute_ok(&self, s: &Stelle) -> Result<(), &'static str> {
        let f = &self.dateien[s.d];
        if f.s(s.k - 1) == "fn" {
            // `#[poise::command] fn ping`: der Funktionsname ist der Befehl
            let fremd = attribute(f, s.k - 1).iter().any(|&(a, _)| !HARMLOSE_ATTRIBUTE.contains(&f.s(a)));
            return if fremd { Err("Ein Attribut an der Funktion benutzt ihren Namen, Umbenennen könnte das Verhalten ändern") } else { Ok(()) };
        }
        if matches!(s.rolle, Rolle::Teil { .. }) {
            // der Typ, in dem Feld oder Variante stehen
            let typ_k = (0..s.k).rev().find(|&j| matches!(f.s(j), "struct" | "enum" | "union" | "impl" | "trait")).unwrap_or(0);
            if !matches!(f.s(typ_k), "impl" | "trait") {
                let fremd = attribute(f, typ_k).iter().any(|&(a, z)| f.s(a) == "derive" && (a + 2..z).any(|j| f.wort(j) && f.s(j + 1) != "::" && !STD_DERIVES.contains(&f.s(j))));
                if fremd {
                    return Err("Der Typ hat ein derive (z. B. serde), das den Namen nach außen benutzt, Umbenennen könnte das Verhalten ändern");
                }
            }
        }
        Ok(())
    }
}

/// Steht der String bei `k` direkt in einem Makro-Aufruf?
fn im_makro(f: &Datei, k: usize, eltern: &[usize]) -> bool {
    let o = eltern[k];
    o != usize::MAX && o > 1 && f.s(o - 1) == "!" && f.wort(o - 2)
}

/// `{alt}`, `{alt:?}`, `{:alt$}` in einem Formattext; `{{alt}}` ist nur Text
fn platzhalter_ersetzen(text: &str, alt: &str, neu: &str) -> String {
    if !text.contains(alt) {
        return text.to_owned();
    }
    let muster = regex::Regex::new(&format!(r"\{{\{{|\{{{0}([:}}])|(\{{\w*:[^{{}}]*?)\b{0}\$", regex::escape(alt))).unwrap();
    let mut s = text.to_owned();
    // `{:a$.a$}` hat zwei Treffer in einem Platzhalter, darum bis sich nichts mehr ändert
    loop {
        let n = muster.replace_all(&s, |c: &regex::Captures| match (c.get(1), c.get(2)) {
            (Some(ende), _) => format!("{{{neu}{}", ende.as_str()),
            (_, Some(davor)) => format!("{}{neu}$", davor.as_str()),
            _ => c[0].to_owned(),
        });
        if n == s {
            return s;
        }
        s = n.into_owned();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Benennt in den Dateien `(Pfad, Text)` um; `§` steht vor dem Namen, auf dem der Cursor sitzt
    fn um(dateien: &[(&str, &str)], neu: &str) -> Result<Vec<String>, &'static str> {
        let (pfad, byte) = dateien.iter().find_map(|(p, t)| t.find('§').map(|b| (*p, b))).unwrap();
        let texte: Vec<(String, String)> = dateien.iter().map(|(p, t)| ((*p).to_owned(), t.replace('§', ""))).collect();
        let plan = Projekt::neu(&texte).umbenennen(pfad, byte, neu, |n| matches!(n, "len" | "push"))?;
        Ok(texte.iter().map(|(p, t)| crate::backend::apply_edits(t, &plan.edits.iter().filter(|e| e.path == *p).collect::<Vec<_>>())).collect())
    }

    fn eins(text: &str, neu: &str) -> Result<String, &'static str> {
        um(&[("src/main.rs", text)], neu).map(|mut v| v.remove(0))
    }

    #[test]
    fn variablen_nur_in_ihrem_bereich() {
        let u = |t: &str| eins(t, "neu").unwrap();
        assert_eq!(u("fn f(§a: u8) -> u8 {\n    println!(\"{a} {a:?} {{a}} a\"); // a\n    a + s.a\n}\nfn g(a: u8) {}"), "fn f(neu: u8) -> u8 {\n    println!(\"{neu} {neu:?} {{a}} a\"); // a\n    neu + s.a\n}\nfn g(a: u8) {}");
        // überdeckt: das zweite `a` ist eine andere Variable
        assert_eq!(u("fn f() {\n    let §a = 1;\n    let a = a + 1;\n    b(a);\n}"), "fn f() {\n    let neu = 1;\n    let a = neu + 1;\n    b(a);\n}");
        assert_eq!(u("fn f(§a: Vec<u8>) {\n    for a in a {\n        b(a);\n    }\n}"), "fn f(neu: Vec<u8>) {\n    for a in neu {\n        b(a);\n    }\n}");
        assert_eq!(u("fn f(§a: Option<u8>) {\n    if let Some(a) = a {\n        b(a);\n    }\n}"), "fn f(neu: Option<u8>) {\n    if let Some(a) = neu {\n        b(a);\n    }\n}");
        assert_eq!(u("fn f(§a: u8) {\n    let g = |a: u8| a + 1;\n    g(a);\n}"), "fn f(neu: u8) {\n    let g = |a: u8| a + 1;\n    g(neu);\n}");
        // Kurzform: das Feld behält seinen Namen
        assert_eq!(u("struct S { a: u8 }\nfn f(§a: u8) -> S {\n    S { a }\n}"), "struct S { a: u8 }\nfn f(neu: u8) -> S {\n    S { a: neu }\n}");
        assert_eq!(u("struct S { a: u8 }\nfn f(s: S) {\n    let S { mut §a } = s;\n    a += 1;\n}"), "struct S { a: u8 }\nfn f(s: S) {\n    let S { a: mut neu } = s;\n    neu += 1;\n}");
        assert!(eins("fn f(§a: u8, neu: u8) {}", "neu").is_err() && eins("const NEU: u8 = 1;\nfn f(§a: u8) {}", "NEU").is_err());
        for falsch in ["fn", "1a", "a b", "", "self"] {
            assert!(eins("fn f(§a: u8) {}", falsch).is_err(), "{falsch}");
        }
    }

    #[test]
    fn ueber_dateien_hinweg() {
        let haupt = "mod a;\nuse a::{laden, Baum};\nfn main() {\n    let b = Baum { hoehe: 1 };\n    b.wachsen();\n    laden(b.hoehe); // laden\n    let v = vec![1];\n    v.len();\n}\n";
        let modul = |s: &str| "pub struct Baum { pub hoehe: u8 }\nimpl Baum {\n    pub fn wachsen(&self) {}\n    pub fn len(&self) {}\n}\npub fn laden(hoehe: u8) {}\n".replacen(s, &format!("§{s}"), 1);
        let u = |s: &str, neu: &str| um(&[("src/main.rs", haupt), ("src/a.rs", &modul(s))], neu).map(|v| v.join("---"));
        let laden = u("laden", "lesen").unwrap();
        assert!(laden.contains("use a::{lesen, Baum}") && laden.contains("lesen(b.hoehe); // laden") && laden.contains("pub fn lesen(hoehe"), "{laden}");
        let feld = u("hoehe", "meter").unwrap();
        assert!(feld.contains("Baum { meter: 1 }") && feld.contains("laden(b.meter)") && feld.contains("pub meter: u8") && feld.contains("laden(hoehe: u8)"), "{feld}");
        let typ = u("Baum", "Strauch").unwrap();
        assert!(typ.contains("use a::{laden, Strauch}") && typ.contains("impl Strauch {") && !typ.contains("Baum"), "{typ}");
        assert!(u("wachsen", "gross").unwrap().contains("b.gross()"));
        // `v.len()` ist sicher ein Vec und bleibt
        assert!(u("len", "groesse").unwrap().contains("v.len()"));
        assert!(u("laden", "Baum").is_err() && u("wachsen", "len").is_err() && u("wachsen", "clone").is_err());
    }

    #[test]
    fn unsicheres_wird_abgelehnt() {
        let nein = |t: &str| assert!(eins(t, "neu").is_err(), "{t}");
        nein("fn f() {\n    std::mem::§swap(a, b);\n}");
        nein("use std::mem::swap;\nfn f() {\n    §swap(a, b);\n}");
        nein("#[derive(Serialize)]\nstruct S { §a: u8 }");
        nein("#[poise::command(slash_command)]\npub async fn §ping() {}");
        nein("struct S;\nimpl std::fmt::Display for S {\n    fn §zeigen(&self) {}\n}");
        nein("mod §a;\n");
        nein("fn §a() {}\nmod x {\n    pub fn a() {}\n}");
        // zwei Typen mit demselben Feld, Typ an einer Stelle unbekannt
        nein("struct A { §x: u8 }\nstruct B { x: u8 }\nfn f() {\n    unbekannt().x;\n}");
        // Typ überall sicher: nur A ändert sich
        assert_eq!(eins("struct A { §x: u8 }\nstruct B { x: u8 }\nfn f(a: A, b: B) {\n    a.x + b.x;\n}", "neu").unwrap(), "struct A { neu: u8 }\nstruct B { x: u8 }\nfn f(a: A, b: B) {\n    a.neu + b.x;\n}");
    }

    /// Beides beim Umbenennen von Syntax selbst gefunden
    #[test]
    fn gleiche_namen_aus_crates_und_std_bleiben() {
        assert_eq!(eins("fn f() -> bool {\n    let §a = true;\n    !a\n}", "neu").unwrap(), "fn f() -> bool {\n    let neu = true;\n    !neu\n}");
        assert_eq!(eins("struct S;\nimpl S {\n    fn §pick(&self) {\n        rfd::Dialog::new().titel(1).pick();\n    }\n}\nfn f() {\n    unbekannt().pick();\n}", "neu").unwrap(), "struct S;\nimpl S {\n    fn neu(&self) {\n        rfd::Dialog::new().titel(1).pick();\n    }\n}\nfn f() {\n    unbekannt().neu();\n}");
        assert!(eins("struct S { §end: u8 }\nfn f() {\n    unbekannt().end;\n}", "neu").is_err());
    }

    #[test]
    fn varianten_und_eigene_traits() {
        assert_eq!(eins("enum E { §A, B(u8) }\nuse E::*;\nfn f(e: E) {\n    match e {\n        E::A => A,\n        E::B(_) => A,\n    };\n}", "Neu").unwrap(), "enum E { Neu, B(u8) }\nuse E::*;\nfn f(e: E) {\n    match e {\n        E::Neu => Neu,\n        E::B(_) => Neu,\n    };\n}");
        assert_eq!(eins("trait T {\n    fn §los(&self);\n}\nimpl T for u8 {\n    fn los(&self) {}\n}\nfn f(x: u8) {\n    x.los();\n}", "neu").unwrap(), "trait T {\n    fn neu(&self);\n}\nimpl T for u8 {\n    fn neu(&self) {}\n}\nfn f(x: u8) {\n    x.neu();\n}");
    }
}
