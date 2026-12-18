//! Alles Neue seit dem 17.12.2026 an einer Stelle. Datei löschen = Syntax baut wieder wie vorher
//! (build.rs schaltet `cfg(neu)` nur ein, wenn diese Datei da ist).

use crate::analyse::{meldung, Lints};
use crate::backend::{Edit, Fix, Problem};
use regex::Regex;
use std::sync::LazyLock;

/// Zusätzliche Tipps zu einer rustc-Meldung, wenn rustc selbst keinen hat.
pub fn hilfe(msg: &str) -> Vec<String> {
    // häufige Methoden, die man aus Versehen wie eine Funktion aufruft oder falsch schreibt
    const METHODEN: [&str; 24] = [
        "unwrap", "unwrap_or", "unwrap_or_else", "unwrap_or_default", "expect", "map", "map_or", "and_then", "ok_or", "is_some", "is_none", "is_ok",
        "is_err", "to_string", "to_owned", "clone", "len", "is_empty", "push", "contains", "iter", "collect", "trim", "parse",
    ];
    let Some(name) = msg.strip_prefix("cannot find function `").and_then(|r| r.strip_suffix("` in this scope")) else { return Vec::new() };
    let klein = name.to_lowercase();
    match METHODEN.iter().find(|m| **m == klein) {
        Some(m) if *m == name => vec![format!("`{m}` ist eine Methode, keine freie Funktion: `wert.{m}(…)`")],
        Some(m) => vec![format!("meintest du `.{m}()`? Methoden ruft man auf einem Wert auf: `wert.{m}(…)`")],
        None => Vec::new(),
    }
}

/// Zusätzliche Korrekturen zu einer rustc-Meldung (Span der Meldung).
pub fn fixes(span: &serde_json::Value) -> Vec<Fix> {
    zahl_statt_text(span).into_iter().collect()
}

/// `let x: i32 = "5";`: rustc schlägt nichts vor, aber Text aus lauter Ziffern, wo eine Zahl erwartet wird, ist eindeutig `5`.
fn zahl_statt_text(span: &serde_json::Value) -> Option<Fix> {
    let label = span["label"].as_str()?;
    let typ = label.strip_prefix("expected `")?.strip_suffix("`, found `&str`")?;
    let zahl = matches!(typ, "i8" | "i16" | "i32" | "i64" | "i128" | "isize" | "u8" | "u16" | "u32" | "u64" | "u128" | "usize" | "f32" | "f64");
    let zeile = &span["text"][0];
    let (von, bis) = (zeile["highlight_start"].as_u64()? as usize - 1, zeile["highlight_end"].as_u64()? as usize - 1);
    let markiert: String = zeile["text"].as_str()?.chars().skip(von).take(bis - von).collect();
    let innen = markiert.strip_prefix('"')?.strip_suffix('"')?.trim();
    let ok = zahl && innen.parse::<f64>().is_ok() && (typ.starts_with('f') || innen.parse::<i128>().is_ok());
    let line = span["line_start"].as_u64()? as usize - 1;
    ok.then(|| Fix {
        label: format!("`{markiert}` → `{innen}`"),
        sure: true,
        edits: vec![Edit { path: span["file_name"].as_str().unwrap_or("").replace('\\', "/"), line, col: von, end_line: line, end_col: bis, text: innen.to_owned() }],
    })
}

/// Zusätzliche Stilregeln. `zeilen`: (Code, Code mit ausgeblendeten Texten, stumm) wie in `analyse::stil_mit`.
pub fn stil(path: &str, zeilen: &[(&str, String, bool)], lints: &Lints, out: &mut Vec<Problem>) {
    if lints.aktiv("needless_range_loop", 's') {
        range_loop(path, zeilen, out);
    }
}

/// for i in 0..v.len() { … v[i] … }: `i` nur zum Indizieren von `v` (wie Clippys needless_range_loop)
fn range_loop(path: &str, zeilen: &[(&str, String, bool)], out: &mut Vec<Problem>) {
    static FOR_LEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\s*)for (\w+) in 0\.\.([A-Za-z_][\w.]*)\.len\(\) \{\s*$").unwrap());
    for (n, (_, maske, stumm)) in zeilen.iter().enumerate() {
        let Some(c) = FOR_LEN.captures(maske).filter(|_| !stumm) else { continue };
        // Zeile, in der der Schleifenrumpf wieder zu ist
        let mut tiefe = 0i64;
        let Some(ende) = (n..zeilen.len()).find(|&j| {
            tiefe += zeilen[j].1.matches('{').count() as i64 - zeilen[j].1.matches('}').count() as i64;
            tiefe <= 0
        }) else { continue };
        let (i, v) = (&c[2], &c[3]);
        let wort = Regex::new(&format!(r"\b{i}\b")).unwrap();
        // `v.push(…)` o. Ä. im Rumpf: dann geht kein Iterator über `v` (Clippy meldet das auch nicht)
        let name = Regex::new(&format!(r"(^|[^\w.]){}\b", regex::escape(v))).unwrap();
        let rumpf: Vec<&str> = (n + 1..ende).map(|x| zeilen[x].1.as_str()).collect();
        let alle: usize = rumpf.iter().map(|z| wort.find_iter(z).count()).sum();
        let index: usize = rumpf.iter().map(|z| z.matches(&format!("{v}[{i}]")).count()).sum();
        let v_alle: usize = rumpf.iter().map(|z| name.find_iter(z).count()).sum();
        // nur, wenn sichtbar ist, dass `v` ein Vec, Slice oder Array ist (eigene Typen mit `[i]` gehen oft anders durch)
        let letzter = v.rsplit('.').next().unwrap_or(v);
        let typ = Regex::new(&format!(r"\b{letzter}\s*:\s*(?:&\s*(?:'\w+\s+)?(?:mut\s+)?)?(?:\[|Vec<)|\blet\s+(?:mut\s+)?{letzter}\s*(?::[^=]+)?=\s*(?:vec!\[|Vec::|\[)")).unwrap();
        let sichtbar = zeilen.iter().any(|z| typ.is_match(z.0));
        if alle > 0 && alle == index && v_alle == index && sichtbar {
            let von = c[1].chars().count();
            let msg = format!("the loop variable `{i}` is only used to index `{v}`");
            out.push(meldung(path, (n, von + 4), (n, von + 4 + i.chars().count()), &msg, format!("consider using an iterator: `for <item> in &{v}`"), None));
        }
    }
}

/// Was über die Typen im Projekt sichtbar ist: Name → geschriebene Typen (Felder, Parameter, `let x: T`,
/// `fn name() -> T`, `let x = T::…`, `vec![…]`, `format!(…)`). Grob, aber reicht, um Fehlalarme auszusortieren.
struct Typen(std::collections::HashMap<String, Vec<String>>);

impl Typen {
    fn neu(texte: &[(String, String)]) -> Typen {
        static DEKL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(\w+)\s*:\s*([^,;=(){}]+)").unwrap());
        static FN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bfn\s+(\w+)\s*(?:<[^>]*>)?\([^)]*\)\s*->\s*([^{;]+)").unwrap());
        static LET: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"\blet\s+(?:mut\s+)?(\w+)\s*=\s*(vec!|format!|"|[A-Z]\w*(?:::|\s*\{)|[^;]*\.to_(?:string|owned)\(\)\s*;)"#).unwrap());
        let mut m: std::collections::HashMap<String, Vec<String>> = std::collections::HashMap::new();
        for (_, t) in texte {
            for c in DEKL.captures_iter(t).chain(FN.captures_iter(t)) {
                m.entry(c[1].to_owned()).or_default().push(c[2].trim().to_owned());
            }
            for c in LET.captures_iter(t) {
                let typ = match &c[2] {
                    "vec!" => "Vec",
                    "\"" => "&str",
                    x if x.starts_with("format!") || x.contains(".to_") => "String",
                    x => x.trim_end_matches([':', '{', ' ']),
                };
                m.entry(c[1].to_owned()).or_default().push(typ.to_owned());
            }
        }
        Typen(m)
    }

    /// Some(true): ein sichtbarer Typ passt, Some(false): Typen sichtbar, keiner passt, None: nichts bekannt
    fn ist(&self, name: &str, passt: &[&str]) -> Option<bool> {
        let typen = self.0.get(name)?;
        Some(typen.iter().any(|t| passt.iter().any(|p| t.contains(p))))
    }
}

/// Letzter Name vor `bis` in der Zeile: `self.rl.history.iter()` → `history`, `devices().into_iter()` → `devices`
fn name_davor(zeile: &str, bis: usize) -> &str {
    let davor = &zeile[..bis];
    let davor = davor.trim_end_matches("()");
    davor.rsplit(|z: char| !z.is_alphanumeric() && z != '_').next().unwrap_or("")
}

/// Stil-Meldungen mit Blick aufs ganze Projekt prüfen: Typen stehen oft in einer anderen Datei.
/// Lieber eine Meldung zu wenig als eine falsche. `texte`: (Pfad, Inhalt) aller .rs-Dateien.
pub fn projekt(out: &mut Vec<Problem>, texte: &[(String, String)]) {
    let typen = Typen::neu(texte);
    const MIT_LEN: [&str; 11] = ["Vec", "[", "VecDeque", "HashMap", "HashSet", "BTreeMap", "BTreeSet", "LinkedList", "BinaryHeap", "IndexMap", "IndexSet"];
    const NICHT_SLICE: [&str; 9] = ["VecDeque", "HashSet", "BTreeSet", "HashMap", "BTreeMap", "LinkedList", "BinaryHeap", "IndexMap", "IndexSet"];
    out.retain(|p| {
        let Some(zeile) = texte.iter().find(|(pfad, _)| *pfad == p.path).and_then(|(_, t)| t.lines().nth(p.line)) else { return true };
        let byte = |zeichen: usize| zeile.char_indices().nth(zeichen).map_or(zeile.len(), |(b, _)| b);
        let (von, bis) = (byte(p.cols.start), byte(p.cols.end));
        let treffer = &zeile[von..bis.max(von)];
        match p.msg.as_str() {
            // VecDeque & Co. haben kein `.to_vec()`
            "called `iter().cloned().collect()` on a slice to create a `Vec`" => typen.ist(name_davor(zeile, von), &NICHT_SLICE) != Some(true),
            // `.keys()`/`.into_keys()` gibt es nur bei Maps, nicht bei `Vec<(K, V)>`
            m if m.starts_with("iterating on a map's") => typen.ist(name_davor(zeile, von), &["HashMap", "BTreeMap", "IndexMap"]) == Some(true),
            m if m.starts_with("you seem to want to iterate on a map's") => {
                let name = treffer.split(" in ").nth(1).unwrap_or("").trim_start_matches('&').trim_end_matches(" {").trim_end_matches(".iter()");
                typen.ist(name.rsplit('.').next().unwrap_or(name), &["HashMap", "BTreeMap", "IndexMap"]) == Some(true)
            }
            // `|x| x == y`: ob `contains(&y)` passt, hängt am Typ (`Vec<String>` gegen `&str` kompiliert nicht)
            "using `contains()` instead of `iter().any()` is more efficient" => treffer.contains("|&") || treffer.contains("| *") || treffer.contains("== &"),
            // Clippy meldet das nur bei Strings, `format!("{x}")` mit einer Zahl ist in Ordnung
            m if m.starts_with("useless use of `format!`: `format!(\"{") => {
                let name = treffer.trim_start_matches("format!(\"").trim_start_matches(['{', '}', '"', ',', ' ']).trim_end_matches([')', '"', '}']);
                typen.ist(name, &["String", "str"]) == Some(true)
            }
            // nur direkt als Argument, nicht in einem `if … { format!(…) }` darin
            "`format!` in a `format!`-like macro args" => zeile[..bis].trim_end().strip_suffix("format!(").is_some_and(|d| d.trim_end().ends_with(',')),
            // `assert!(x)` braucht ein echtes bool, `json["x"]` ist keins
            "used `assert_eq!` with a literal bool" => {
                let ausdruck = treffer.trim_end_matches(';').trim_end_matches(')').trim_end_matches("true").trim_end_matches("false");
                !ausdruck.trim_end().trim_end_matches(',').trim_end().ends_with(']')
            }
            m if m.starts_with("approximate value of") => genug_stellen(treffer, m),
            // `.len()` gibt es nur bei echten Sammlungen, nicht bei jedem Typ mit `.iter()`
            m if m.starts_with("called `.iter().count()`") || m.starts_with("called `.into_iter().count()`") => typen.ist(name_davor(zeile, von), &MIT_LEN) == Some(true),
            // `.get(n)` gibt es bei Vec, Slice und VecDeque, nicht bei jedem Typ mit `.iter()`
            m if m.starts_with("called `.iter().nth()`") || m.starts_with("called `.iter_mut().nth()`") => typen.ist(name_davor(zeile, von), &["Vec", "[", "VecDeque"]) == Some(true),
            "called `.bytes().nth()` on a `str`" => typen.ist(name_davor(zeile, von), &["str", "String"]) != Some(false),
            // `a.append(&mut b)` gibt es nur bei Vec und VecDeque
            // nur das Ziel prüfen: die Quelle kommt oft aus einem `match`-Muster, kurze Namen wie `x` stehen im Projekt mit vielen Typen
            "use of `extend` instead of `append` for adding the full range of a second vector" => typen.ist(name_davor(zeile, von), &["Vec", "VecDeque"]) != Some(false),
            // `.bytes()` von `io::Read` (Datei, Puffer …) liefert Ergebnisse, kein `.len()`
            "using long and hard to read `.bytes().count()`" => typen.ist(name_davor(zeile, von), &["str", "String"]) != Some(false),
            _ => true,
        }
    });
}

/// Wie Clippy: so viele gültige Stellen (ohne führende Nullen) muss die Zahl haben, sonst ist sie kein Versuch der Konstante
fn genug_stellen(zahl: &str, msg: &str) -> bool {
    let stellen = zahl.chars().filter(char::is_ascii_digit).skip_while(|&z| z == '0').count();
    let mindestens = if msg.contains("::PI`") || msg.contains("::TAU`") { 3 } else if msg.contains("::E`") || msg.contains("FRAC_1_PI`") { 4 } else { 5 };
    stellen >= mindestens
}

/// Erklärt eine Zeile wie `Wissen::zeile`, nimmt bei Methoden aber den Typ, der in der Datei steht:
/// `zahlen.insert(…)` mit `zahlen: HashMap<…>` ist `HashMap::insert`, nicht `Vec::insert`.
pub fn zeile(w: &crate::analyse::Wissen, line: &str, datei: &str) -> Vec<crate::analyse::Hinweis> {
    let mut hs = w.zeile(line);
    if !hs.iter().any(|h| h.code.starts_with('.')) {
        return hs;
    }
    // shortcut: Typen nur für den zuletzt gefragten Text gemerkt (Zeiger + Länge), reicht, weil die GUI pro Bild dieselbe Datei fragt
    static MERK: LazyLock<std::sync::Mutex<Option<(usize, usize, Typen)>>> = LazyLock::new(|| std::sync::Mutex::new(None));
    let mut merk = MERK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let schluessel = (datei.as_ptr() as usize, datei.len());
    if merk.as_ref().map(|m| (m.0, m.1)) != Some(schluessel) {
        *merk = Some((schluessel.0, schluessel.1, Typen::neu(&[(String::new(), datei.to_owned())])));
    }
    let typen = &merk.as_ref().unwrap().2;
    for h in &mut hs {
        let Some(name) = h.code.strip_prefix('.').and_then(|c| c.strip_suffix("()")) else { continue };
        let Some(pos) = line.find(&format!(".{name}(")) else { continue };
        let Some(geschrieben) = typen.0.get(name_davor(line, pos)) else { continue };
        if let Some((k, wirkung, kat)) = geschrieben.iter().flat_map(|t| kandidaten(t)).find_map(|k| w.methode_von(name, &k).map(|(a, b)| (k, a, b))) {
            // die Atomic-Texte in der Datenbank kommen von AtomicBool
            h.text = if k == "Atomic" { wirkung.replace("das bool", "den Atomic-Wert").replace("dem bool", "dem Atomic-Wert") } else { wirkung.to_owned() };
            h.kategorie = kat.to_owned();
        }
    }
    hs
}

/// Erklärung zum Wort unter der Maus: (Zeile ab 0, Text). `zeichen` zählt in Zeichen ab Dateianfang.
pub fn wort_erklaerung(w: &crate::analyse::Wissen, datei: &str, zeichen: usize) -> Option<(usize, String)> {
    let byte = datei.char_indices().nth(zeichen).map_or(datei.len(), |(b, _)| b);
    let ist_wort = |z: char| z.is_alphanumeric() || z == '_';
    let anfang = datei[..byte].rfind(|z: char| !ist_wort(z)).map_or(0, |i| i + datei[i..].chars().next().map_or(1, char::len_utf8));
    let ende = datei[byte..].find(|z: char| !ist_wort(z)).map_or(datei.len(), |i| byte + i);
    let wort = &datei[anfang..ende];
    if wort.is_empty() || wort.starts_with(|z: char| z.is_ascii_digit()) {
        return None;
    }
    let zeile_nr = datei[..anfang].matches('\n').count();
    let zeile_start = datei[..anfang].rfind('\n').map_or(0, |i| i + 1);
    let zeile_text = datei[zeile_start..].split('\n').next().unwrap_or("");
    let methode = datei[..anfang].ends_with('.');
    let passt = |code: &str| {
        if methode {
            return code == format!(".{wort}()");
        }
        code == wort || code == format!("{wort}!") || code.ends_with(&format!("::{wort}")) || code.split_whitespace().last() == Some(wort)
    };
    let h = w.zeile_in(zeile_text, datei).into_iter().find(|h| passt(&h.code))?;
    Some((zeile_nr, format!("{}: {}", h.code, h.text)))
}

/// Vorschlag einsetzen: das angefangene Wort vor dem Cursor (Zeichen `c`) wird zu `name()`.
/// Gibt den neuen Cursor in Zeichen zurück: in den Klammern.
pub fn vorschlag_einsetzen(text: &mut String, c: usize, name: &str) -> usize {
    let b = text.char_indices().nth(c).map_or(text.len(), |(i, _)| i);
    let s = text[..b].char_indices().rev().take_while(|(_, z)| z.is_alphanumeric() || *z == '_').last().map_or(b, |(i, _)| i);
    let anfang = text[..s].chars().count();
    text.replace_range(s..b, &format!("{name}()"));
    anfang + name.chars().count() + 1
}

/// Klammern und Anführungszeichen automatisch schließen. `von..bis` ist die Auswahl in Zeichen.
/// Gibt den neuen Cursor zurück, wenn die Eingabe hier erledigt wurde, sonst None (normal tippen).
/// `'` bleibt aus: in Rust steht es meist allein (`'a`, `'static`).
pub fn tippen(text: &mut String, von: usize, bis: usize, eingabe: &str) -> Option<usize> {
    let byte = |t: &str, c: usize| t.char_indices().nth(c).map_or(t.len(), |(i, _)| i);
    let (a, b) = (byte(text, von), byte(text, bis));
    let danach = text[b..].chars().next();
    let zu = match eingabe {
        "(" => ')',
        "[" => ']',
        "{" => '}',
        "\"" => '"',
        ")" | "]" | "}" => {
            // steht das schließende Zeichen schon da: nur drüberspringen
            return (von == bis && danach == eingabe.chars().next()).then_some(von + 1);
        }
        _ => return None,
    };
    if von != bis {
        // Auswahl einklammern
        let innen = text[a..b].to_owned();
        text.replace_range(a..b, &format!("{eingabe}{innen}{zu}"));
        return Some(bis + 2);
    }
    if eingabe == "\"" {
        if danach == Some('"') {
            return Some(von + 1); // schließendes `"` schon da
        }
        let davor = text[..a].chars().next_back();
        if davor.is_some_and(|z| z.is_alphanumeric() || z == '"' || z == '\\') {
            return None; // `r"`, `b"`, mitten im Wort oder nach `\`: nicht verdoppeln
        }
    }
    // nur vor Leerraum, Zeilenende, Satzzeichen oder einer schließenden Klammer, sonst stört es beim Umschreiben
    if danach.is_some_and(|z| !z.is_whitespace() && !")]};,.".contains(z)) {
        return None;
    }
    text.insert_str(a, &format!("{eingabe}{zu}"));
    Some(von + 1)
}

/// Backspace zwischen einem leeren Paar `(|)`: beide Zeichen weg. Gibt den neuen Cursor zurück.
pub fn rueckschritt(text: &mut String, c: usize) -> Option<usize> {
    let b = text.char_indices().nth(c).map_or(text.len(), |(i, _)| i);
    let davor = text[..b].chars().next_back()?;
    let danach = text[b..].chars().next()?;
    if !["()", "[]", "{}", "\"\""].contains(&format!("{davor}{danach}").as_str()) {
        return None;
    }
    text.replace_range(b - davor.len_utf8()..b + danach.len_utf8(), "");
    Some(c - 1)
}

/// Typnamen in der Datenbank zu einem geschriebenen Typ, außen zuerst:
/// `Arc<Mutex<Vec<u8>>>` → Arc, Mutex, Vec, slice; `AtomicUsize` → Atomic; `&[u8]` → slice
fn kandidaten(typ: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for w in typ.split(|z: char| !z.is_alphanumeric() && z != '_').filter(|w| w.starts_with(|z: char| z.is_ascii_uppercase()) || *w == "str") {
        out.push(if w.starts_with("Atomic") { "Atomic".to_owned() } else { w.to_owned() });
        if w == "Vec" {
            out.push("slice".to_owned()); // Vec erbt die Slice-Methoden (swap, sort, …)
        }
    }
    if typ.replace("mut ", "").trim_start_matches(['&', ' ']).starts_with('[') {
        out.insert(0, "slice".to_owned());
    }
    out
}

/// Deutsche Texte für die Meldungen oben.
pub fn deutsch(msg: &str) -> Option<String> {
    static MUSTER: LazyLock<Vec<(Regex, &str)>> = LazyLock::new(|| {
        [
            (r"^the loop variable `(.+)` is only used to index `(.+)`$", "Die Schleife zählt `$1` nur, um `$2` durchzugehen: direkt über die Elemente laufen"),
            (r"^consider using an iterator: `(.+)`$", "besser direkt über die Elemente: `$1`"),
        ]
            .into_iter()
            .map(|(re, de)| (Regex::new(re).unwrap(), de))
            .collect()
    });
    MUSTER.iter().find(|(re, _)| re.is_match(msg)).map(|(re, de)| re.replace(msg, *de).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zahl_in_anfuehrungszeichen() {
        let span = |label: &str, zeile: &str| serde_json::json!({"label": label, "file_name": "src/main.rs", "line_start": 3,
            "text": [{"text": zeile, "highlight_start": 21, "highlight_end": 24}]});
        let fix = zahl_statt_text(&span("expected `i32`, found `&str`", "    let zahl: i32 = \"5\";")).unwrap();
        assert_eq!((fix.edits[0].line, fix.edits[0].col, fix.edits[0].end_col, fix.edits[0].text.as_str()), (2, 20, 23, "5"));
        assert!(zahl_statt_text(&span("expected `i32`, found `&str`", "    let zahl: i32 = \"x\";")).is_none());
        assert!(zahl_statt_text(&span("expected `String`, found `&str`", "    let zahl: i32 = \"5\";")).is_none());
        assert!(zahl_statt_text(&span("expected `u8`, found `&str`", "    let zahl: i32 = \"1.5\";")).is_none());
    }

    #[test]
    fn kein_to_vec_bei_vecdeque() {
        let haupt = "fn f(rl: &Rl) {\n    let a = rl.history.iter().cloned().collect::<Vec<_>>();\n    let b = v.iter().cloned().collect::<Vec<_>>();\n}\n";
        let typen = "pub struct Rl {\n    pub history: VecDeque<u8>,\n}\n";
        let mut out = crate::analyse::stil("src/main.rs", haupt);
        let vorher = out.iter().filter(|p| p.msg.contains("iter().cloned()")).count();
        projekt(&mut out, &[("src/main.rs".into(), haupt.into()), ("src/http.rs".into(), typen.into())]);
        let nachher: Vec<usize> = out.iter().filter(|p| p.msg.contains("iter().cloned()")).map(|p| p.line).collect();
        assert_eq!((vorher, nachher), (2, vec![2]));
    }

    /// Stil-Meldungen für `haupt` (src/main.rs) nach dem Projekt-Filter; `typen` liegt als zweite Datei daneben
    fn nach_filter(haupt: &str, typen: &str) -> Vec<String> {
        let mut out = crate::analyse::stil("src/main.rs", haupt);
        projekt(&mut out, &[("src/main.rs".into(), haupt.into()), ("src/typen.rs".into(), typen.into())]);
        out.into_iter().map(|p| format!("{}: {}", p.line + 1, p.msg)).collect()
    }

    #[test]
    fn keine_fehlalarme_ohne_passenden_typ() {
        let hat = |haupt: &str, typen: &str, msg: &str| nach_filter(haupt, typen).iter().any(|m| m.contains(msg));
        // contains(): `Vec<String>` gegen `&str` geht nicht, `*x == y` schon
        assert!(!hat("fn f(id: &str) {\n    let a = installed.iter().any(|i| i == id);\n}\n", "", "contains()"));
        assert!(hat("fn f(t: u64) {\n    let a = roles.iter().any(|r| *r == t);\n}\n", "", "contains()"));
        // format!("{x}"): nur bei Strings
        assert!(!hat("fn f(x: f32) {\n    let a = format!(\"{x}\");\n}\n", "", "useless use of `format!`"));
        assert!(hat("fn f(x: String) {\n    let a = format!(\"{x}\");\n}\n", "", "useless use of `format!`"));
        // format! im if innerhalb von format!: Clippy schweigt
        assert!(!hat("fn f() {\n    let a = format!(\"x{}\", if b { format!(\"{c}\") } else { String::new() });\n}\n", "", "format!`-like"));
        assert!(hat("fn f() {\n    println!(\"{}\", format!(\"{c}\"));\n}\n", "", "format!`-like"));
        // 0.7071 hat nur 4 Stellen, Clippy will für FRAC_1_SQRT_2 mindestens 5
        assert!(!hat("fn f() {\n    let q = 0.7071;\n}\n", "", "FRAC_1_SQRT_2"));
        assert!(hat("fn f() {\n    let q = 0.70710678;\n}\n", "", "FRAC_1_SQRT_2"));
        // assert_eq!(json["x"], true): ein JSON-Wert ist kein bool
        assert!(!hat("fn f() {\n    assert_eq!(v[\"isError\"], true);\n}\n", "", "literal bool"));
        assert!(hat("fn f() {\n    assert_eq!(v.is_empty(), true);\n}\n", "", "literal bool"));
        assert!(hat("fn f() {\n    assert_eq!(not_in(&[], &tag).unwrap(), true);\n}\n", "", "literal bool"));
        // into_keys() gibt es nur bei Maps: `devices()` liefert hier einen Vec von Paaren
        let paare = "fn f() -> Vec<String> {\n    devices().into_iter().map(|(n, _)| n).collect()\n}\n";
        assert!(!hat(paare, "fn devices() -> Vec<(String, u8)> {\n    Vec::new()\n}\n", "map's keys"));
        assert!(hat(paare, "fn devices() -> HashMap<String, u8> {\n    HashMap::new()\n}\n", "map's keys"));
        // .iter().count() → .len() nur bei sichtbaren Sammlungen
        assert!(hat("fn f(v: &[u8]) {\n    let n = v.iter().count();\n}\n", "", "iter().count()"));
        assert!(!hat("fn f(baum: &Baum) {\n    let n = baum.iter().count();\n}\n", "", "iter().count()"));
        assert!(!hat("fn f(datei: File) {\n    let n = datei.bytes().count();\n}\n", "", "bytes().count()"));
        assert!(hat("fn f(s: &str) {\n    let n = s.bytes().count();\n}\n", "", "bytes().count()"));
        assert!(hat("fn f(v: Vec<u8>) {\n    let n = v.iter().nth(2);\n}\n", "", "iter().nth()"));
        assert!(!hat("fn f(set: Menge) {\n    let n = set.iter().nth(2);\n}\n", "", "iter().nth()"));
        assert!(hat("fn f(mut a: Vec<u8>, mut b: Vec<u8>) {\n    a.extend(b.drain(..));\n}\n", "", "instead of `append`"));
        assert!(!hat("fn f(mut a: HashSet<u8>, mut b: Vec<u8>) {\n    a.extend(b.drain(..));\n}\n", "", "instead of `append`"));
        assert!(!hat("fn f(m: &serde_json::Map<String, Value>) {\n    for (_, x) in m {\n        g(x);\n    }\n}\n", "", "map's values"));
    }

    #[test]
    fn tipp_bei_methode_als_funktion() {
        assert_eq!(hilfe("cannot find function `unWrap_or` in this scope"), ["meintest du `.unwrap_or()`? Methoden ruft man auf einem Wert auf: `wert.unwrap_or(…)`"]);
        assert_eq!(hilfe("cannot find function `unwrap_or` in this scope"), ["`unwrap_or` ist eine Methode, keine freie Funktion: `wert.unwrap_or(…)`"]);
        assert!(hilfe("cannot find function `berechne` in this scope").is_empty());
    }

    #[test]
    fn erklaerung_unter_der_maus() {
        let w = crate::analyse::tests::test_wissen();
        let datei = "fn main() {\n    let mut v = Vec::new();\n    v.push(1);\n}\n";
        let bei = |wort: &str| wort_erklaerung(&w, datei, datei[..datei.find(wort).unwrap()].chars().count() + 1);
        assert_eq!(bei("push").map(|(n, t)| (n, t.starts_with(".push(): "))), Some((2, true)));
        assert_eq!(bei("main"), Some((0, "fn main: definiert die Funktion `main`".to_owned())));
        assert!(bei("1);").is_none(), "Zahlen erklärt man nicht");
    }

    #[test]
    fn vorschlag_mit_der_maus() {
        let mut t = "v.pu\nweiter".to_owned();
        assert_eq!(vorschlag_einsetzen(&mut t, 4, "push_str"), 11);
        assert_eq!(t, "v.push_str()\nweiter");
        let mut t = "größe.le".to_owned();
        assert_eq!(vorschlag_einsetzen(&mut t, 8, "len"), 10);
        assert_eq!(t, "größe.len()");
    }

    #[test]
    fn klammern_automatisch_schliessen() {
        let tipp = |t: &str, von: usize, bis: usize, e: &str| {
            let mut t = t.to_owned();
            let c = tippen(&mut t, von, bis, e);
            (t, c)
        };
        assert_eq!(tipp("f", 1, 1, "("), ("f()".into(), Some(2)));
        assert_eq!(tipp("let v = ;", 8, 8, "["), ("let v = [];".into(), Some(9)));
        assert_eq!(tipp("x", 1, 1, "\""), ("x".into(), None), "mitten im Wort nicht");
        assert_eq!(tipp("let s = ", 8, 8, "\""), ("let s = \"\"".into(), Some(9)));
        assert_eq!(tipp("f()", 2, 2, ")"), ("f()".into(), Some(3)), "über `)` springen");
        assert_eq!(tipp("f(", 2, 2, ")"), ("f(".into(), None), "kein `)` da: normal tippen");
        assert_eq!(tipp("a + b", 0, 5, "("), ("(a + b)".into(), Some(7)), "Auswahl einklammern");
        assert_eq!(tipp("fx", 1, 1, "("), ("fx".into(), None), "vor einem Wort nicht");
        assert_eq!(tipp("'a", 0, 0, "'"), ("'a".into(), None));
        assert_eq!(tipp("größe", 5, 5, "("), ("größe()".into(), Some(6)));
        let mut t = "f()".to_owned();
        assert_eq!((rueckschritt(&mut t, 2), t.as_str()), (Some(1), "f"));
        let mut t = "f(x)".to_owned();
        assert_eq!((rueckschritt(&mut t, 2), t.as_str()), (None, "f(x)"));
    }

    #[test]
    fn typen_fuer_methoden() {
        assert_eq!(kandidaten("Arc<Mutex<Vec<u8>>>"), ["Arc", "Mutex", "Vec", "slice"]);
        assert_eq!(kandidaten("AtomicUsize"), ["Atomic"]);
        assert_eq!(kandidaten("&mut [u8]"), ["slice"]);
        assert_eq!(kandidaten("HashMap<String, u32>"), ["HashMap", "String"]);
    }

    #[test]
    fn schleife_nur_zum_indizieren() {
        let m = |t: &str| crate::analyse::stil("a.rs", t).into_iter().filter(|p| p.msg.contains("only used to index")).count();
        assert_eq!(m("fn f(v: &[i32]) {\n    for i in 0..v.len() {\n        s += v[i];\n    }\n}"), 1);
        // `i` oder `v` auch anders benutzt, oder anderes Array: keine Meldung
        assert_eq!(m("fn f(v: &[i32]) {\n    for i in 0..v.len() {\n        println!(\"{}\", i);\n        s += v[i];\n    }\n}"), 0);
        assert_eq!(m("fn f(v: &[i32]) {\n    for i in 0..v.len() {\n        s += w[i];\n    }\n}"), 0);
        assert_eq!(m("fn f(v: &mut Vec<i32>) {\n    for i in 0..v.len() {\n        v.push(v[i]);\n    }\n}"), 0);
        assert_eq!(m("struct S {\n    v: Vec<u8>,\n}\nfn f(&self) {\n    for i in 0..self.v.len() {\n        s += self.v[i];\n    }\n}"), 1);
        assert_eq!(m("fn f() {\n    let mut v = vec![1, 2];\n    for i in 0..v.len() {\n        v[i] += 1;\n    }\n}"), 1);
        // eigener Typ (z. B. indexmap::Slice): Typ unbekannt, keine Meldung
        assert_eq!(m("fn f(slice: &mut Slice<i32, i32>) {\n    for i in 0..slice.len() {\n        slice[i] += 1;\n    }\n}"), 0);
        assert_eq!(crate::analyse::deutsch("the loop variable `i` is only used to index `v`").unwrap(), "Die Schleife zählt `i` nur, um `v` durchzugehen: direkt über die Elemente laufen");
    }
}
