//! Alles Neue seit dem 17.12.2026 an einer Stelle. Datei löschen = Syntax baut wieder wie vorher
//! (build.rs schaltet `cfg(neu)` nur ein, wenn diese Datei da ist).

use crate::analyse::{meldung, Lints};
use crate::backend::{Edit, Fix, Problem};
use regex::Regex;
use std::sync::LazyLock;

/// Zusätzliche Tipps zu einer rustc-Meldung, wenn rustc selbst keinen hat.
#[path = "verstehen.rs"]
pub mod verstehen;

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
    zahl_statt_text(span).or_else(|| mut_statt_lesen(span)).into_iter().collect()
}

/// `f(&x)`, wo `&mut` erwartet wird: rustc sagt das nur, ohne Korrektur.
fn mut_statt_lesen(span: &serde_json::Value) -> Option<Fix> {
    if span["label"] != "types differ in mutability" {
        return None;
    }
    let zeile = &span["text"][0];
    let von = zeile["highlight_start"].as_u64()? as usize - 1;
    // `f(r)` mit `let r = &x` bleibt: da muss die andere Stelle geändert werden
    let mut ab = zeile["text"].as_str()?.chars().skip(von);
    if ab.next() != Some('&') || ab.next() == Some('&') {
        return None;
    }
    let line = span["line_start"].as_u64()? as usize - 1;
    Some(Fix {
        label: crate::backend::MUT_AUFRUF.to_owned(),
        sure: true,
        edits: vec![Edit { path: span["file_name"].as_str()?.replace('\\', "/"), line, col: von + 1, end_line: line, end_col: von + 1, text: "mut ".to_owned() }],
    })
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
    for (r, re) in TYP_REGELN.iter().zip(TYP_RE.iter()) {
        if !lints.typen_pruefen || !lints.aktiv(r.0, r.1) {
            continue;
        }
        for (n, (_, maske, stumm)) in zeilen.iter().enumerate() {
            if *stumm {
                continue;
            }
            for c in re.captures_iter(maske) {
                let m = c.get(0).expect("Treffer");
                // `assert!(a < b)` ist ein Makro, kein `!`
                if r.2.starts_with('!') && maske[..m.start()].ends_with(|z: char| z.is_alphanumeric() || z == '_') {
                    continue;
                }
                let ch = |b: usize| maske[..b].chars().count();
                let fix = (!r.5.is_empty()).then(|| {
                    let mut neu = String::new();
                    c.expand(r.5, &mut neu);
                    (neu, true)
                });
                out.push(meldung(path, (n, ch(m.start())), (n, ch(m.end())), r.3, r.4.to_owned(), fix));
            }
        }
    }
}

/// Regeln, die nur bei einem bestimmten Typ stimmen. `stil` meldet Kandidaten, `projekt()` behält nur die mit sicherem Typ.
/// Spalten: Lint (wie bei Clippy), Gruppe ('s' Standard, 'p' streng), Muster (`@` = Ausdruck), Meldung, deutsch, Ersatz.
#[rustfmt::skip]
pub(crate) const TYP_REGELN: [(&str, char, &str, &str, &str, &str); 7] = [
    ("clone_on_copy", 's', r"\b@\.clone\(\)", "using `clone` on a type which implements the `Copy` trait", "`.clone()` ist bei Copy-Typen (Zahlen, bool, char) unnötig: einfach den Wert nehmen, bei einer Referenz `*x`", ""),
    // vor `unnecessary_cast`: `x.abs() as u32` passt auf beide, an derselben Stelle bleibt nur die erste
    ("cast_abs_to_unsigned", 's', r"\b@\.abs\(\) as (u8|u16|u32|u64|u128|usize)\b", "casting the result of `abs()` to an unsigned type", "`.unsigned_abs()` nehmen: `.abs()` läuft beim kleinsten Wert über", "$1.unsigned_abs() as $2"),
    ("unnecessary_cast", 's', r"\b@ as (i8|i16|i32|i64|i128|isize|u8|u16|u32|u64|u128|usize|f32|f64)\b", "casting to the same type is unnecessary", "Hat schon genau diesen Typ: ` as …` weglassen", "$1"),
    ("neg_cmp_op_on_partial_ord", 's', r"!\(\s*@\s*(?:<=|>=|<|>)[^()&|]*\)", "the use of negated comparison operators on partially ordered types produces code that is hard to read and refactor, please consider using the `partial_cmp` method instead, to make it clear that the two values could be incomparable", "Bei Kommazahlen ist `!(a < b)` nicht dasselbe wie `a >= b` (wegen NaN): lieber `partial_cmp` nehmen", ""),
    ("iter_next_slice", 's', r"\b@\.iter\(\)\.next\(\)", "using `.iter().next()` on a `Vec`", "Kürzer: `.first()`", "$1.first()"),
    ("implicit_clone", 'p', r"\b@\.to_string\(\)", "implicitly cloning a `String` by calling `to_string` on its dereferenced type", "Das ist schon ein `String`: `.clone()` sagt klarer, dass kopiert wird", "$1.clone()"),
    ("stable_sort_primitive", 'p', r"\b@\.sort\(\)", "used `sort` on primitive type", "Bei Zahlen, bool und char ist `.sort_unstable()` schneller und gibt dasselbe", "$1.sort_unstable()"),
];

static TYP_RE: LazyLock<Vec<Regex>> = LazyLock::new(|| TYP_REGELN.iter().map(|r| Regex::new(&r.2.replace('@', crate::analyse::AUSDRUCK)).unwrap()).collect());

const MIT_VORZEICHEN: [&str; 7] = ["i8", "i16", "i32", "i64", "i128", "isize", "{ganz}"];

/// Typ-Regel `r` für den Treffer an Byte `von` (Zeilenanfang `start`) prüfen; passt beim Ersatz nach, wo der Typ ihn genauer macht
fn typ_regel(i: usize, pj: &verstehen::Projekt, p: &mut Problem, start: usize, von: usize, treffer: &str) -> bool {
    let Some(c) = TYP_RE[i].captures(treffer) else { return false };
    let Some(t) = c.get(1).and_then(|g| pj.typ_vor(&p.path, start + von + g.end())) else { return false };
    let k = t.kopf.as_str();
    match TYP_REGELN[i].0 {
        "clone_on_copy" => ZAHL.contains(&k) || matches!(k, "bool" | "char") || pj.ist_copy(&t),
        "unnecessary_cast" => k == &c[2],
        "cast_abs_to_unsigned" => {
            // gleiche Breite (`i32` → `u32`): das `as` fällt auch weg
            if k[1..] == c[2][1..] {
                if let Some(e) = p.fixes.first_mut().and_then(|f| f.edits.first_mut()) {
                    e.text = format!("{}.unsigned_abs()", &c[1]);
                }
            }
            MIT_VORZEICHEN.contains(&k)
        }
        "neg_cmp_op_on_partial_ord" => matches!(k, "f32" | "f64" | "{komma}"),
        "iter_next_slice" => k == "Vec",
        "implicit_clone" => k == "String",
        "stable_sort_primitive" => matches!(k, "Vec" | "[]") && t.arg(0).is_some_and(|e| GANZ_ORD.contains(&e.kopf.as_str()) || e.kopf == "bool"),
        _ => false,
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
        // ob `v` sicher ein Vec, Slice oder Array ist, prüft `projekt()` mit dem Code-Versteher
        if alle > 0 && alle == index && v_alle == index {
            let von = c[1].chars().count();
            let msg = format!("the loop variable `{i}` is only used to index `{v}`");
            out.push(meldung(path, (n, von + 4), (n, von + 4 + i.chars().count()), &msg, format!("consider using an iterator: `for <item> in &{v}`"), None));
        }
    }
}

/// Der sicher bekannte Typ hat einen dieser Köpfe (siehe `verstehen::Typ`)
fn ist(t: Option<verstehen::Typ>, koepfe: &[&str]) -> bool {
    t.is_some_and(|t| koepfe.contains(&t.kopf.as_str()))
}

/// Stil-Meldungen mit Blick aufs ganze Projekt prüfen: Typen stehen oft in einer anderen Datei.
/// Regeln, die einen Typ brauchen, bleiben nur, wenn der eigene Code-Versteher den Typ sicher kennt.
/// `texte`: (Pfad, Inhalt) aller .rs-Dateien.
pub fn projekt(out: &mut Vec<Problem>, texte: &[(String, String)]) {
    let pj = verstehen::Projekt::neu(texte);
    let nach_pfad: std::collections::HashMap<&str, &str> = texte.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
    out.retain_mut(|p| {
        let Some(&text) = nach_pfad.get(p.path.as_str()) else { return true };
        let Some(zeile) = text.lines().nth(p.line) else { return true };
        let start: usize = text.split_inclusive('\n').take(p.line).map(str::len).sum();
        let byte = |zeichen: usize| zeile.char_indices().nth(zeichen).map_or(zeile.len(), |(b, _)| b);
        let (von, bis) = (byte(p.cols.start), byte(p.cols.end));
        let treffer = &zeile[von..bis.max(von)];
        if let Some(i) = TYP_REGELN.iter().position(|r| r.3 == p.msg) {
            let treffer = treffer.to_owned();
            return typ_regel(i, &pj, p, start, von, &treffer);
        }
        // Typ des Ausdrucks direkt vor Byte `b` der Zeile
        let vor = |b: usize| pj.typ_vor(&p.path, start + b);
        match p.msg.as_str() {
            // `.to_vec()` gibt es nur bei Slices, Arrays und Vec
            "called `iter().cloned().collect()` on a slice to create a `Vec`" => ist(vor(von), &["Vec", "[]"]),
            // `.keys()`/`.into_keys()` gibt es nur bei Maps, nicht bei `Vec<(K, V)>`
            m if m.starts_with("iterating on a map's") => ist(vor(von), &["HashMap", "BTreeMap"]),
            m if m.starts_with("you seem to want to iterate on a map's") => {
                let Some(klammer) = zeile[von..].find(" {").map(|k| von + k) else { return false };
                let ende = [".iter()", ".iter_mut()"].iter().find_map(|x| zeile[..klammer].strip_suffix(x)).map_or(klammer, str::len);
                ist(vor(ende), &["HashMap", "BTreeMap"])
            }
            // `|x| x == y`: ob `contains(&y)` passt, hängt am Typ (`Vec<String>` gegen `&str` kompiliert nicht)
            "using `contains()` instead of `iter().any()` is more efficient" => treffer.contains("|&") || treffer.contains("| *") || treffer.contains("== &"),
            // Clippy meldet das nur bei Strings, `format!("{x}")` mit einer Zahl ist in Ordnung
            m if m.starts_with("useless use of `format!`: `format!(\"{") => {
                let name = treffer.trim_start_matches("format!(\"").trim_start_matches(['{', '}', '"', ',', ' ']).trim_end_matches([')', '"', '}']);
                ist(pj.typ_von(&p.path, name, start + von), &["String", "str"])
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
            // bei sicherer Sammlung ist `.len()` auch sicher richtig: dann darf `--fix` es einsetzen
            m if m.starts_with("called `.iter().count()`") || m.starts_with("called `.into_iter().count()`") => {
                let ok = ist(vor(von), &SAMMLUNG);
                if ok {
                    p.fixes.iter_mut().for_each(|f| f.sure = true);
                }
                ok
            }
            // Elemente, die Copy sind: Clippy schlägt `.copied()` vor (bleibt ein Hinweis: ob `x` eine Referenz ist, weiß Syntax nicht)
            "you are using an explicit closure for cloning elements" => {
                let ok = empfaenger_passt(&pj, p, start, von, treffer);
                let element = vor(von).and_then(|t| t.arg(0));
                if ok && treffer.contains(".clone()") && element.is_some_and(|e| ZAHL.contains(&e.kopf.as_str()) || matches!(e.kopf.as_str(), "bool" | "char") || pj.ist_copy(&e)) {
                    "you are using an explicit closure for copying elements".clone_into(&mut p.msg);
                    for f in &mut p.fixes {
                        "Kürzer: `.copied()`".clone_into(&mut f.label);
                        f.edits.iter_mut().for_each(|e| ".copied()".clone_into(&mut e.text));
                    }
                    p.help = vec!["Kürzer: `.copied()`".to_owned()];
                }
                ok
            }
            // `.get(n)` gibt es bei Vec, Slice und VecDeque, nicht bei jedem Typ mit `.iter()`
            m if m.starts_with("called `.iter().nth()`") || m.starts_with("called `.iter_mut().nth()`") => ist(vor(von), &["Vec", "[]", "VecDeque"]),
            // `.bytes()` von `io::Read` (Datei, Puffer …) liefert Ergebnisse, kein `.len()` und kein `.as_bytes()`
            "called `.bytes().nth()` on a `str`" | "using long and hard to read `.bytes().count()`" => ist(vor(von), &["str", "String"]),
            // `a.append(&mut b)` gibt es nur, wenn beide ein Vec sind
            "use of `extend` instead of `append` for adding the full range of a second vector" => {
                let quelle = zeile[von..].find(".drain(").map(|k| von + k);
                ist(vor(von), &["Vec"]) && quelle.is_some_and(|q| ist(vor(q), &["Vec"]))
            }
            // `for i in 0..v.len()`: nur bei sicherem Vec, Slice oder Array
            m if m.starts_with("the loop variable `") => {
                let v = m.split('`').nth(3).unwrap_or("");
                zeile.find(&format!("..{v}.len()")).is_some_and(|k| ist(vor(k + 2 + v.len()), &["Vec", "[]"]))
            }
            // `.map(|x| *x = 0).count()`: das `map` wirkt sehr wohl (Clippy meldet das auch nicht)
            m if m.starts_with("this call to `map()` won't have an effect") => {
                static WIRKUNG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^=!<>]=[^=]|\(").unwrap());
                let rumpf = treffer.trim_start_matches(".map(").split_once('|').and_then(|(_, r)| r.split_once('|')).map_or("", |(_, r)| r);
                !WIRKUNG.is_match(rumpf.trim_end_matches(".count()").trim_end_matches(')'))
            }
            _ => empfaenger_passt(&pj, p, start, von, treffer),
        }
    });
    crate::analyse::eine_pro_stelle(out);
}

const SAMMLUNG: [&str; 9] = ["Vec", "[]", "VecDeque", "HashMap", "HashSet", "BTreeMap", "BTreeSet", "LinkedList", "BinaryHeap"];
const LEERBAR: [&str; 11] = ["Vec", "[]", "VecDeque", "HashMap", "HashSet", "BTreeMap", "BTreeSet", "LinkedList", "BinaryHeap", "str", "String"];
const TEXT: [&str; 2] = ["str", "String"];
const ZAHL: [&str; 16] = ["u8", "u16", "u32", "u64", "u128", "usize", "i8", "i16", "i32", "i64", "i128", "isize", "f32", "f64", "{ganz}", "{komma}"];
const GANZ_ORD: [&str; 14] = ["u8", "u16", "u32", "u64", "u128", "usize", "i8", "i16", "i32", "i64", "i128", "isize", "{ganz}", "char"];
const OHNE_VORZEICHEN: [&str; 6] = ["u8", "u16", "u32", "u64", "u128", "usize"];

/// Eigene Stil-Regeln, deren Vorschlag nur bei bestimmten Typen stimmt: erlaubte Köpfe des Empfängers
/// (siehe `verstehen::Typ`). None: die Regel braucht keinen Typ.
fn bedarf(name: &str, treffer: &str) -> Option<&'static [&'static str]> {
    Some(match name {
        "len_zero" | "iter_skip_next" | "useless_conversion" => &LEERBAR,
        "comparison_to_empty" | "cmp_owned" | "needless_as_bytes" | "trim_split_whitespace" | "chars_next_cmp" | "chars_last_cmp" | "needless_splitn" | "manual_split_once" | "manual_trim" | "single_char_pattern" | "case_sensitive_file_extension_comparisons" | "str_split_at_newline" => &TEXT,
        "partialeq_to_none" | "option_as_ref_deref" | "option_map_or_none" => &["Option"],
        "nonminimal_bool" if treffer.contains(".is_some()") || treffer.contains(".is_none()") => &["Option"],
        "nonminimal_bool" if treffer.contains(".is_ok()") || treffer.contains(".is_err()") => &["Result"],
        // `!(a < b)` → `a >= b` stimmt nur ohne NaN, also nicht bei Kommazahlen
        "nonminimal_bool" if treffer.starts_with("!(") && treffer.contains(['<', '>']) => &GANZ_ORD,
        "identity_op" | "erasing_op" | "modulo_one" | "neg_multiply" | "int_plus_one" | "manual_clamp" => &ZAHL,
        "manual_ignore_case_cmp" => &["str", "String", "[]", "u8", "char"],
        "drain_collect" if treffer.contains("::<Vec<_>>") => &["Vec"],
        "drain_collect" => &[],
        "manual_is_power_of_two" => &OHNE_VORZEICHEN,
        "unwrap_or_default" | "unnecessary_map_or" | "bind_instead_of_map" | "unnecessary_lazy_evaluations" | "or_fun_call" | "and_then_identity" | "map_unwrap_or" | "expect_fun_call" => &["Option", "Result"],
        "ok_expect" | "redundant_pattern_matching" | "map_err_ignore" => &["Result"],
        "iter_nth_zero" | "filter_next" | "map_flatten" | "needless_collect" | "iter_skip_zero" | "filter_map_identity" | "flat_map_identity" | "suspicious_map" | "unnecessary_min_or_max" | "unnecessary_fold" | "option_filter_map" | "result_filter_map" | "filter_map_next" => &["Iterator"],
        "search_is_some" => &["Iterator", "str", "String"],
        "map_clone" | "map_identity" => &["Iterator", "Option", "Result"],
        "single_char_add_str" | "format_push_string" | "redundant_as_str" => &["String"],
        "is_digit_ascii_radix" | "to_digit_is_some" => &["char"],
        "duration_subsec" => &["Duration"],
        // `HashMap::iter` läuft nicht rückwärts
        "double_ended_iterator_last" | "manual_next_back" => &["Vec", "[]", "VecDeque", "BTreeMap", "BTreeSet", "LinkedList", "str", "String"],
        // VecDeque hat `.front()` statt `.first()` und kein `sort`
        "unnecessary_sort_by" | "chunks_by_zero" | "get_first" | "naive_bytecount" => &["Vec", "[]"],
        "get_unwrap" => &["Vec", "[]", "VecDeque", "HashMap", "BTreeMap"],
        "vec_resize_to_zero" => &["Vec", "VecDeque"],
        "verbose_file_reads" => &["File"],
        _ => return None,
    })
}

/// Meldung → (Lint, Muster) aller eigenen Regeln mit dieser Meldung, Muster wie in `analyse` übersetzt
type Regeln = Vec<(&'static str, &'static str, Regex)>;

fn regeln_zu(msg: &str) -> &'static [(&'static str, &'static str, Regex)] {
    static KARTE: LazyLock<std::collections::HashMap<&'static str, Regeln>> = LazyLock::new(|| {
        let mut m: std::collections::HashMap<&str, Regeln> = std::collections::HashMap::new();
        for &(name, roh, en, ..) in crate::analyse::REGELN_ROH {
            if let Ok(re) = Regex::new(&format!("^(?:{})", roh.replace('@', crate::analyse::AUSDRUCK))) {
                m.entry(en).or_default().push((name, roh, re));
            }
        }
        m
    });
    KARTE.get(msg).map_or(&[], Vec::as_slice)
}

/// Braucht die Regel hinter der Meldung einen bestimmten Typ, muss der Empfänger ihn sicher haben.
/// Empfänger: bei `@`-Mustern Gruppe 1, bei `.methode(…)`-Mustern der Ausdruck direkt davor.
fn empfaenger_passt(pj: &verstehen::Projekt, p: &Problem, start: usize, von: usize, treffer: &str) -> bool {
    for (name, roh, re) in regeln_zu(&p.msg) {
        let Some(koepfe) = bedarf(name, treffer) else { continue };
        let Some(c) = re.captures(treffer) else { continue };
        let ende = if roh.contains('@') { c.get(1).map(|g| von + g.end()) } else { roh.starts_with("\\.").then_some(von) };
        let Some(e) = ende else { return true }; // ohne Empfänger (`if let Err(_) = …`) prüft schon der Compiler den Typ
        let Some(typ) = pj.typ_vor(&p.path, start + e) else { return false };
        // Methoden gehen durch Box/Rc/Arc durch; `mem::take` (drain_collect) nimmt dagegen den äußeren Typ
        let stufen = if *name == "drain_collect" { vec![&typ] } else { typ.mit_deref() };
        return stufen.iter().any(|t| koepfe.contains(&t.kopf.as_str()) || *name == "len_zero" && pj.hat_methode(t, "is_empty"));
    }
    true
}

/// Wie Clippy: so viele gültige Stellen (ohne führende Nullen) muss die Zahl haben, sonst ist sie kein Versuch der Konstante
fn genug_stellen(zahl: &str, msg: &str) -> bool {
    let stellen = zahl.chars().filter(char::is_ascii_digit).skip_while(|&z| z == '0').count();
    let mindestens = if msg.contains("::PI`") || msg.contains("::TAU`") { 3 } else if msg.contains("::E`") || msg.contains("FRAC_1_PI`") { 4 } else { 5 };
    stellen >= mindestens
}

/// Projektordner und Pfad der Datei darin
pub type Ort<'a> = Option<(&'a std::path::Path, &'a str)>;

/// Weckt das Fenster, wenn das Projekt fertig gelesen ist. Nicht gesetzt (syntax-check, Tests): dann wird gewartet.
pub static WECKER: std::sync::OnceLock<crate::backend::Wake> = std::sync::OnceLock::new();

type Liste = Vec<(String, std::path::PathBuf, std::time::SystemTime)>;

/// Was der Hintergrund auf der Platte gefunden hat
enum Fund {
    Gleich,
    /// einzelne Dateien mit neuem Inhalt
    Einzeln(Liste, Vec<(String, String)>),
    Neu(Liste, Box<verstehen::Projekt>),
}

fn nachsehen(root: &std::path::Path, alt: Option<Liste>) -> Fund {
    let liste = crate::backend::rs_liste(root);
    if let Some(alt) = alt.filter(|a| a.len() == liste.len() && a.iter().zip(&liste).all(|(x, y)| x.0 == y.0)) {
        let anders: Liste = alt.iter().zip(&liste).filter(|(x, y)| x.2 != y.2).map(|(_, y)| y.clone()).collect();
        if anders.is_empty() {
            return Fund::Gleich;
        }
        if anders.len() <= 20 {
            let texte = crate::backend::rs_lesen(&anders);
            return Fund::Einzeln(liste, texte);
        }
    }
    let projekt = verstehen::Projekt::neu(&crate::backend::rs_lesen(&liste));
    Fund::Neu(liste, Box::new(projekt))
}

#[derive(Default)]
struct Stand {
    root: std::path::PathBuf,
    /// die offene Datei: steht im Projekt mit ihrem ungespeicherten Inhalt
    offen: String,
    projekt: Option<Box<verstehen::Projekt>>,
    liste: Option<Liste>,
    lauf: Option<std::sync::mpsc::Receiver<Fund>>,
    nachgesehen: Option<std::time::Instant>,
}

impl Stand {
    /// Liest das Projekt im Hintergrund und übernimmt, was fertig ist.
    fn aktualisieren(&mut self) {
        let mut warten = std::time::Duration::ZERO;
        if self.lauf.is_none() && self.nachgesehen.is_none_or(|n| n.elapsed().as_secs() >= 2) {
            let (tx, rx) = std::sync::mpsc::channel();
            let (root, alt) = (self.root.clone(), self.liste.clone());
            std::thread::spawn(move || {
                let _ = tx.send(nachsehen(&root, alt));
                if let Some(w) = WECKER.get() {
                    w();
                }
            });
            self.lauf = Some(rx);
            if self.projekt.is_none() {
                warten = std::time::Duration::from_millis(50); // kleine Projekte sind so schnell da, dass nichts flackert
            }
        }
        let Some(rx) = &self.lauf else { return };
        let fund = if WECKER.get().is_none() { rx.recv().ok() } else { rx.recv_timeout(warten).ok() };
        let Some(fund) = fund else {
            if matches!(rx.try_recv(), Err(std::sync::mpsc::TryRecvError::Disconnected)) {
                self.lauf = None;
                self.nachgesehen = Some(std::time::Instant::now());
            }
            return;
        };
        self.lauf = None;
        self.nachgesehen = Some(std::time::Instant::now());
        match fund {
            Fund::Gleich => {}
            Fund::Einzeln(liste, texte) => {
                self.liste = Some(liste);
                if let Some(p) = &mut self.projekt {
                    for (pfad, text) in texte.iter().filter(|(p, _)| *p != self.offen) {
                        p.ersetzen(pfad, text);
                    }
                }
            }
            Fund::Neu(liste, projekt) => {
                self.liste = Some(liste);
                self.offen.clear();
                wegwerfen(self.projekt.replace(projekt));
            }
        }
    }
}

/// Ein großes Projekt freizugeben dauert auch: nicht im Fenster
fn wegwerfen(p: Option<Box<verstehen::Projekt>>) {
    if p.is_some() {
        std::thread::spawn(move || drop(p));
    }
}

/// Das verstandene Projekt zur offenen Datei: `datei` ist ihr ungespeicherter Stand, die anderen kommen von der Platte.
/// Ohne `ort` zählt nur die Datei selbst. None: das Projekt wird noch gelesen, dann lieber nichts sagen.
fn mit_projekt<R>(ort: Ort, datei: &str, tu: impl FnOnce(&verstehen::Projekt, &str) -> R) -> Option<R> {
    thread_local! {
        static STAND: std::cell::RefCell<Stand> = std::cell::RefCell::default();
    }
    let (root, pfad) = ort.unwrap_or((std::path::Path::new(""), ""));
    STAND.with_borrow_mut(|s| {
        if s.root != root {
            wegwerfen(s.projekt.take());
            *s = Stand { root: root.to_owned(), ..Stand::default() };
        }
        if ort.is_some() {
            s.aktualisieren();
        } else if s.projekt.is_none() {
            s.projekt = Some(Box::default());
        }
        let p = s.projekt.as_mut()?;
        if s.offen != pfad {
            // die vorige Datei zählt wieder so, wie sie auf der Platte steht
            if !s.offen.is_empty() {
                let text = crate::backend::read_text(&root.join(&s.offen)).map_or_else(String::new, |t| t.0);
                p.ersetzen(&s.offen, &text);
            }
            s.offen = pfad.to_owned();
        }
        p.ersetzen(pfad, datei);
        Some(tu(p, pfad))
    })
}

/// Erklärt eine Zeile wie `Wissen::zeile`, sagt aber nur, was sicher ist:
/// - Methoden nach dem Typ, den der Code-Versteher kennt: `zahlen.insert(…)` mit `zahlen: HashMap<…>` ist `HashMap::insert`.
///   Ohne sicheren Typ steht dabei, bei welchem Typ der Text gilt.
/// - Texte zu Crates und std nur, wenn der Name wirklich von dort kommt: ein eigenes `enum Event` ist kein Discord-Ereignis.
///
/// `line` muss ein Stück von `datei` sein, sonst ist die Stelle unbekannt.
pub fn zeile(w: &crate::analyse::Wissen, line: &str, datei: &str, ort: Ort) -> Vec<crate::analyse::Hinweis> {
    let mut hs = w.zeile(line);
    if !hs.iter().any(|h| h.code.starts_with('.') || h.code.contains("::") || w.crate_herkunft(h).is_some()) {
        return hs;
    }
    let en = w.englisch;
    let versatz = (line.as_ptr() as usize).checked_sub(datei.as_ptr() as usize).filter(|&v| v + line.len() <= datei.len());
    let fertig = mit_projekt(ort, datei, |pj, pfad| {
        hs.retain_mut(|h| {
            if let Some(name) = h.code.strip_prefix('.').and_then(|c| c.strip_suffix("()")).map(str::to_owned) {
                methode_erklaeren(w, pj, pfad, h, &name, versatz.zip(line.find(&format!(".{name}"))).map(|(v, p)| v + p));
                return true;
            }
            let herkunft = w.crate_herkunft(h);
            let schluessel = h.code.trim_end_matches('!').to_owned();
            if let Some(attr) = schluessel.strip_prefix("#[") {
                // `#[tokio::main]` nennt die Crate selbst; sonst muss der Name importiert sein
                let name = attr.trim_end_matches([']', ')']).trim_start_matches("derive(");
                let erst = line.split(|z: char| !z.is_alphanumeric() && z != '_' && z != ':').find(|t| t.rsplit("::").next() == Some(name)).unwrap_or(name).split("::").next().unwrap_or(name).to_owned();
                return herkunft.is_none_or(|c| c.contains(&erst.as_str()) || pj.aus_crate(pfad, &erst, c));
            }
            if herkunft.is_none() && !schluessel.contains("::") {
                return true;
            }
            // so weit nach links, wie der Pfad geschrieben ist: `tokio::time::sleep` statt `time::sleep`
            let voll = line.split(|z: char| !z.is_alphanumeric() && z != '_' && z != ':').map(|t| t.trim_matches(':')).find(|t| {
                *t == schluessel || t.ends_with(&format!("::{schluessel}")) || (h.code.ends_with('!') && schluessel.ends_with(&format!("::{t}")) && !t.is_empty()) || t.starts_with(&format!("{schluessel}::"))
            });
            let Some(voll) = voll else { return herkunft.is_none() };
            let erst = voll.split("::").next().unwrap_or(voll);
            let stimmt = match herkunft {
                Some(c) => c.contains(&erst) && !pj.nicht_std(pfad, erst) || pj.aus_crate(pfad, erst, c),
                None => !pj.nicht_std(pfad, erst),
            };
            if stimmt {
                return true;
            }
            let Some((von, f)) = schluessel.rsplit_once("::").filter(|_| !h.code.ends_with('!')) else { return false };
            h.text = match (f, en) {
                ("new", false) => format!("erstellt ein neues `{von}`"),
                ("new", true) => format!("creates a new `{von}`"),
                (_, false) => format!("ruft `{f}` aus `{von}` auf"),
                (_, true) => format!("calls `{f}` from `{von}`"),
            };
            h.kategorie = "sonstiges".into();
            true
        });
    });
    if fertig.is_some() { hs } else { Vec::new() }
}

/// Text für `.name()`; `punkt`: Byte des Punkts in der Datei
fn methode_erklaeren(w: &crate::analyse::Wissen, pj: &verstehen::Projekt, pfad: &str, h: &mut crate::analyse::Hinweis, name: &str, punkt: Option<usize>) {
    let en = w.englisch;
    let typ = punkt.and_then(|p| pj.typ_vor(pfad, p));
    let std_typ = typ.as_ref().filter(|t| t.aus_std());
    let treffer = std_typ.and_then(|t| kandidaten(&t.text).into_iter().find_map(|k| w.methode_von(name, &k).map(|(a, b)| (k, a, b))));
    if let Some((k, wirkung, kat)) = treffer {
        // die Atomic-Texte in der Datenbank kommen von AtomicBool
        h.text = if k == "Atomic" {
            wirkung.replace("das bool", "den Atomic-Wert").replace("dem bool", "dem Atomic-Wert").replace("AtomicBool", "atomic").replace("bool", "value")
        } else {
            wirkung.to_owned()
        };
        h.kategorie = kat.to_owned();
        return;
    }
    let nur_aufruf = |h: &mut crate::analyse::Hinweis| {
        h.text = if en { format!("calls the method `{name}`") } else { format!("ruft die Methode `{name}` auf") };
        h.kategorie = "sonstiges".into();
    };
    if let Some(t) = typ.as_ref().filter(|t| pj.hat_methode(t, name)) {
        let von = t.anzeige().unwrap_or_default();
        h.text = if en { format!("calls the method `{name}` of `{von}`") } else { format!("ruft die Methode `{name}` von `{von}` auf") };
        h.kategorie = "sonstiges".into();
        return;
    }
    if let Some(crates) = w.crate_herkunft(h) {
        // shortcut: bei fremden Crates kennt Syntax die Typen nicht; sicher genug ist es nur, wenn die Datei die Crate nutzt,
        // keine andere HTTP-Crate dabei ist und niemand im Projekt eine Methode so nennt
        const ANDERE: [&str; 9] = ["axum", "actix_web", "hyper", "http", "ureq", "rocket", "warp", "eyre", "color_eyre"];
        let da = crates.iter().any(|c| pj.nutzt_crate(pfad, c)) && !ANDERE.iter().any(|c| pj.nutzt_crate(pfad, c)) && !pj.hat_fn(name);
        if !da || typ.is_some() {
            nur_aufruf(h);
        }
        return;
    }
    let typen = w.methoden_typen(name);
    // eigener Typ, oder ein eigener könnte gemeint sein: der Text aus der Datenbank gehört nicht sicher hierher
    if typen.is_empty() || typ.as_ref().is_some_and(|t| !t.aus_std()) || pj.hat_fn(name) {
        nur_aufruf(h);
        return;
    }
    h.kategorie = "sonstiges".into();
    if let [t] = typen[..] {
        let text = w.methode_von(name, t).map_or("", |m| m.0);
        h.text = if en { format!("on `{t}`: {text}") } else { format!("bei `{t}`: {text}") };
        return;
    }
    h.text = mehrere_typen(&typen, en);
}

fn mehrere_typen(typen: &[&str], en: bool) -> String {
    let liste = typen.iter().take(3).copied().collect::<Vec<_>>().join(", ");
    let mehr = if typen.len() > 3 { ", …" } else { "" };
    if en {
        format!("exists on several types ({liste}{mehr}), which one is meant here is not certain")
    } else {
        format!("gibt es bei mehreren Typen ({liste}{mehr}), welcher hier gemeint ist, steht nicht sicher fest")
    }
}

/// Vorschläge nach `wert.`: steht der Typ sicher fest, nur was es dort wirklich gibt (bei eigenen Typen auch Felder).
/// `punkt`: Byte des Punkts. Gibt (Name, Text, ist Methode) zurück.
pub fn vorschlaege(w: &crate::analyse::Wissen, datei: &str, ort: Ort, punkt: usize, prefix: &str, max: usize) -> Vec<(String, String, bool)> {
    let en = w.englisch;
    mit_projekt(ort, datei, |pj, pfad| {
        let mut out: Vec<(String, String, bool)> = Vec::new();
        if let Some(typ) = pj.typ_vor(pfad, punkt) {
            for t in typ.mit_deref() {
                let von = t.anzeige().unwrap_or_default();
                for (n, methode) in pj.eigene_namen(t).into_iter().filter(|(n, _)| n.starts_with(prefix)) {
                    let text = match (methode, en) {
                        (true, false) => format!("Methode von `{von}`"),
                        (true, true) => format!("method of `{von}`"),
                        (false, false) => format!("Feld von `{von}`"),
                        (false, true) => format!("field of `{von}`"),
                    };
                    out.push((n, text, methode));
                }
            }
            if typ.aus_std() {
                let mut typen = kandidaten(&typ.text);
                if typ.kopf == "Iterator" {
                    typen = vec!["Iterator".into()];
                }
                out.extend(w.methoden_mit(prefix, &typen).into_iter().map(|(n, t)| (n.to_owned(), t.to_owned(), true)));
            }
        }
        if out.is_empty() {
            out = w
                .vorschlaege(prefix, max)
                .into_iter()
                .map(|(n, text)| {
                    let typen = w.methoden_typen(n);
                    let text = match typen[..] {
                        [t] => format!("{} `{t}`: {text}", if en { "on" } else { "bei" }),
                        [] => text.to_owned(),
                        _ => mehrere_typen(&typen, en),
                    };
                    (n.to_owned(), text, true)
                })
                .collect();
        }
        out.retain(|(n, _, _)| n != prefix);
        out.truncate(max);
        out
    })
    .unwrap_or_default()
}

/// Erklärung zum Wort unter der Maus: (Zeile ab 0, Text). `zeichen` zählt in Zeichen ab Dateianfang.
pub fn wort_erklaerung(w: &crate::analyse::Wissen, datei: &str, ort: Ort, zeichen: usize) -> Option<(usize, String)> {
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
    let h = w.zeile_in(zeile_text, datei, ort).into_iter().find(|h| passt(&h.code))?;
    Some((zeile_nr, format!("{}: {}", h.code, h.text)))
}

/// Benennt den Namen bei `byte` in `pfad` überall im Projekt um, siehe umbenennen.rs
pub fn umbenennen(w: Option<&crate::analyse::Wissen>, texte: &[(String, String)], pfad: &str, byte: usize, neu: &str) -> Result<verstehen::Plan, &'static str> {
    // ohne Datenbank: jeder Name könnte auch aus std sein
    verstehen::Projekt::neu(texte).umbenennen(pfad, byte, neu, |n| w.is_none_or(|w| !w.methoden_typen(n).is_empty()))
}

/// Wort beim Zeichen `c`
pub fn wort_bei(text: &str, c: usize) -> Option<(usize, String)> {
    let byte = text.char_indices().nth(c).map_or(text.len(), |(b, _)| b);
    let t = verstehen::lexen(text).into_iter().find(|t| t.art == verstehen::Art::Wort && t.von <= byte && byte <= t.bis)?;
    Some((t.von, text[t.von..t.bis].to_owned()))
}

/// Typ unter der Maus (Zeichen `zeichen` in `datei`), so sicher wie die Regeln: sonst None.
pub fn typ_hover(root: &std::path::Path, pfad: &str, datei: &str, zeichen: usize) -> Option<String> {
    let byte = datei.char_indices().nth(zeichen).map_or(datei.len(), |(b, _)| b);
    mit_projekt(Some((root, pfad)), datei, |pj, pfad| pj.typ_am_wort(pfad, byte)?.anzeige()).flatten()
}

/// Vorschlag einsetzen: das angefangene Wort vor dem Cursor (Zeichen `c`) wird zu `name()`.
/// Gibt den neuen Cursor in Zeichen zurück: in den Klammern. Felder (`methode` = false) bekommen keine.
pub fn vorschlag_einsetzen(text: &mut String, c: usize, name: &str, methode: bool) -> usize {
    let b = text.char_indices().nth(c).map_or(text.len(), |(i, _)| i);
    let s = text[..b].char_indices().rev().take_while(|(_, z)| z.is_alphanumeric() || *z == '_').last().map_or(b, |(i, _)| i);
    let anfang = text[..s].chars().count();
    text.replace_range(s..b, &if methode { format!("{name}()") } else { name.to_owned() });
    anfang + name.chars().count() + usize::from(methode)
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
    let kopf = typ.replace("mut ", "");
    let kopf = kopf.trim_start_matches(['&', ' ']);
    if kopf.starts_with('[') {
        out.insert(0, "slice".to_owned());
    }
    // Zahlen/char/bool nur, wenn sie selbst der Typ sind (nicht `Vec<u8>`); die Datenbank führt
    // die Ganzzahl-Methoden unter i32/u8/usize, Kommazahlen unter f64
    if ["char", "bool", "f64", "u8", "i32", "usize"].contains(&kopf) {
        out.push(kopf.to_owned());
    } else if kopf == "f32" {
        out.push("f64".to_owned());
    } else if ["i8", "i16", "i64", "i128", "isize"].contains(&kopf) {
        out.push("i32".to_owned());
    } else if ["u16", "u32", "u64", "u128"].contains(&kopf) {
        out.push("usize".to_owned());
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
    TYP_REGELN
        .iter()
        .find(|r| r.3 == msg)
        .map(|r| r.4.to_owned())
        .or_else(|| MUSTER.iter().find(|(re, _)| re.is_match(msg)).map(|(re, de)| re.replace(msg, *de).into_owned()))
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
        let haupt = "fn f(rl: &Rl, v: &[u8]) {\n    let a = rl.history.iter().cloned().collect::<Vec<_>>();\n    let b = v.iter().cloned().collect::<Vec<_>>();\n}\n";
        let typen = "use std::collections::VecDeque;\npub struct Rl {\n    pub history: VecDeque<u8>,\n}\n";
        let mut out = crate::analyse::stil("src/main.rs", haupt);
        let vorher = out.iter().filter(|p| p.msg.contains("iter().cloned()")).count();
        projekt(&mut out, &[("src/main.rs".into(), haupt.into()), ("src/http.rs".into(), typen.into())]);
        let nachher: Vec<usize> = out.iter().filter(|p| p.msg.contains("iter().cloned()")).map(|p| p.line).collect();
        assert_eq!((vorher, nachher), (2, vec![2]));
    }

    /// Stil-Meldungen für `haupt` (src/main.rs) nach dem Projekt-Filter; `typen` liegt als zweite Datei daneben
    /// Wie im echten Ablauf: Stil-Regeln mit Kandidaten für Typ-Regeln, dann der Typ-Filter
    fn pruefen(haupt: &str, l: &Lints) -> Vec<Problem> {
        let l = Lints { typen_pruefen: true, ..l.clone() };
        let mut out = crate::analyse::stil_mit("src/main.rs", haupt, &l);
        projekt(&mut out, &[("src/main.rs".into(), haupt.into())]);
        out
    }

    fn nach_filter(haupt: &str, typen: &str) -> Vec<String> {
        let mut out = crate::analyse::stil("src/main.rs", haupt);
        projekt(&mut out, &[("src/main.rs".into(), haupt.into()), ("src/typen.rs".into(), typen.into())]);
        out.into_iter().map(|p| format!("{}: {}", p.line + 1, p.msg)).collect()
    }

    #[test]
    fn neue_regeln_nur_mit_sicherem_typ() {
        let hat = |haupt: &str, msg: &str| pruefen(haupt, &Lints::default()).iter().any(|p| p.msg.contains(msg));
        let fix = |haupt: &str, msg: &str| pruefen(haupt, &Lints::default()).into_iter().find(|p| p.msg.contains(msg)).and_then(|p| p.fixes.first().map(|f| f.edits[0].text.clone()));
        // clone auf Copy-Typen
        assert!(hat("fn f(x: u8) {\n    let a = x.clone();\n}\n", "implements the `Copy`"));
        assert!(hat("fn f(v: Vec<char>) {\n    for c in &v {\n        let a = c.clone();\n    }\n}\n", "implements the `Copy`"));
        assert!(!hat("fn f(x: String) {\n    let a = x.clone();\n}\n", "implements the `Copy`"));
        assert!(!hat("fn f<T: Copy>(x: T) {\n    let a = x.clone();\n}\n", "implements the `Copy`"));
        assert!(hat("#[derive(Clone, Copy)]\npub struct Span(u32);\nfn f(s: Span) {\n    let a = s.clone();\n}\n", "implements the `Copy`"));
        assert!(!hat("#[derive(Clone)]\npub struct Span(u32);\nfn f(s: Span) {\n    let a = s.clone();\n}\n", "implements the `Copy`"));
        assert!(!hat("#[derive(Clone, Copy)]\npub struct P<T>(T);\nfn f(s: P<String>) {\n    let a = s.clone();\n}\n", "implements the `Copy`"));
        assert!(hat("#[derive(Clone)]\nstruct K;\nimpl Copy for K {}\nfn f(s: K) {\n    let a = s.clone();\n}\n", "implements the `Copy`"));
        // gleicher Typ gecastet
        assert_eq!(fix("fn f(v: &[u8]) {\n    let n = v.len() as usize;\n}\n", "same type").as_deref(), Some("v.len()"));
        assert!(!hat("fn f(x: u32) {\n    let n = x as usize;\n}\n", "same type"));
        assert!(!hat("fn f() {\n    let x = 5;\n    let n = x as i32;\n}\n", "same type"));
        // abs() → unsigned_abs()
        assert_eq!(fix("fn f(x: i32) {\n    let n = x.abs() as u32;\n}\n", "`abs()`").as_deref(), Some("x.unsigned_abs()"));
        assert_eq!(fix("fn f(x: i32) {\n    let n = x.abs() as u64;\n}\n", "`abs()`").as_deref(), Some("x.unsigned_abs() as u64"));
        assert!(!hat("fn f(x: f64) {\n    let n = x.abs() as u32;\n}\n", "`abs()`"));
        // !(a < b) bei Kommazahlen
        assert!(hat("fn f(a: f64, b: f64) -> bool {\n    !(a < b)\n}\n", "partial_cmp"));
        assert!(!hat("fn f(a: u8, b: u8) -> bool {\n    !(a < b)\n}\n", "partial_cmp"));
        assert!(!hat("fn f(a: f64, b: f64) {\n    assert!(a < b);\n}\n", "partial_cmp"));
        assert!(!hat("fn f(a: f64, b: f64) -> bool {\n    !(a > 0.0 && b > 0.0)\n}\n", "partial_cmp"));
        // auch mit `pedantic`: `nonminimal_bool` an derselben Stelle fällt bei Kommazahlen weg und verdrängt nichts
        assert!(pruefen("fn f(a: f64, b: f64) -> bool {\n    !(a < b)\n}\n", &Lints { streng: true, ..Lints::default() }).iter().any(|p| p.msg.contains("partial_cmp")));
        // .iter().next() nur bei Vec (bei `&[T]` meldet Clippy das nicht)
        assert_eq!(fix("fn f(v: Vec<u8>) {\n    let a = v.iter().next();\n}\n", ".iter().next()").as_deref(), Some("v.first()"));
        assert!(!hat("fn f(v: &[u8]) {\n    let a = v.iter().next();\n}\n", ".iter().next()"));
        // String.to_string() → clone() (streng, wie Clippy)
        let streng = Lints { streng: true, ..Lints::default() };
        let kopie = |t: &str| pruefen(t, &streng).into_iter().find(|p| p.msg.starts_with("implicitly cloning")).map(|p| p.fixes[0].edits[0].text.clone());
        assert_eq!(kopie("fn f(s: String) {\n    let t = s.to_string();\n}\n").as_deref(), Some("s.clone()"));
        assert_eq!(kopie("fn f(s: &str) {\n    let t = s.to_string();\n}\n"), None);
        assert_eq!(kopie("fn f(s: u8) {\n    let t = s.to_string();\n}\n"), None);
        // .iter().count(): bei sicherem Vec ein sicherer Fix, sonst gar nichts
        let zaehlen = |t: &str| pruefen(t, &Lints::default()).into_iter().find(|p| p.msg.contains(".iter().count()")).map(|p| p.fixes[0].sure);
        assert_eq!(zaehlen("fn f(v: Vec<u8>) {\n    let n = v.iter().count();\n}\n"), Some(true));
        assert_eq!(zaehlen("fn f(v: impl Iterator<Item = u8>) {\n    let n = v.iter().count();\n}\n"), None);
        // .map(|x| x.clone()) bei Zahlen: .copied()
        let karte = |t: &str| pruefen(t, &Lints::default()).into_iter().find(|p| p.msg.starts_with("you are using an explicit closure")).map(|p| (p.msg, p.fixes[0].edits[0].text.clone()));
        let (msg, fix) = karte("fn f(v: Vec<u8>) {\n    let w: Vec<u8> = v.iter().map(|x| x.clone()).collect();\n}\n").expect("Treffer");
        assert_eq!((msg.as_str(), fix.as_str()), ("you are using an explicit closure for copying elements", ".copied()"));
        let (msg, _) = karte("fn f(v: Vec<String>) {\n    let w: Vec<String> = v.iter().map(|x| x.clone()).collect();\n}\n").expect("Treffer");
        assert_eq!(msg, "you are using an explicit closure for cloning elements");
        // stable_sort_primitive ist streng: nur, wenn eingeschaltet
        let l = Lints { streng: true, ..Lints::default() };
        let sortiert = |t: &str| pruefen(t, &l).iter().any(|p| p.msg == "used `sort` on primitive type");
        assert!(sortiert("fn f(mut v: Vec<u32>) {\n    v.sort();\n}\n"));
        assert!(!sortiert("fn f(mut v: Vec<String>) {\n    v.sort();\n}\n"));
        assert!(!hat("fn f(mut v: Vec<u32>) {\n    v.sort();\n}\n", "primitive type"));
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
        assert!(hat(paare, "use std::collections::HashMap;\nfn devices() -> HashMap<String, u8> {\n    HashMap::new()\n}\n", "map's keys"));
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
    fn regeln_nur_beim_passenden_typ() {
        let hat = |haupt: &str, msg: &str| nach_filter(haupt, "").iter().any(|m| m.contains(msg));
        // `.get(0)` → `.first()`: nur bei Vec und Slice
        assert!(hat("fn f(v: &[u8]) {\n    let a = v.get(0);\n}\n", "first element"));
        assert!(!hat("use std::collections::HashMap;\nfn f(m: HashMap<u8, u8>) {\n    let a = m.get(0);\n}\n", "first element"));
        assert!(!hat("fn f(m: Ding) {\n    let a = m.get(0);\n}\n", "first element"));
        // `.len() == 0` → `.is_empty()`: eigener Typ hat vielleicht kein is_empty
        assert!(hat("fn f(s: &str) -> bool {\n    s.len() == 0\n}\n", "length comparison"));
        assert!(!hat("fn f(b: &Baum) -> bool {\n    b.len() == 0\n}\n", "length comparison"));
        // `.is_power_of_two()` gibt es nur ohne Vorzeichen
        assert!(hat("fn f(x: u32) -> bool {\n    x.count_ones() == 1\n}\n", "is_power_of_two"));
        assert!(!hat("fn f(x: i32) -> bool {\n    x.count_ones() == 1\n}\n", "is_power_of_two"));
        // Iterator-Ketten: nur, wenn sicher ein Iterator davor steht
        assert!(hat("fn f(v: Vec<u8>) {\n    let a = v.iter().filter(|x| **x > 1).next();\n}\n", "filter(..).next()"));
        assert!(!hat("fn f(v: Ding) {\n    let a = v.filter(|x| *x > 1).next();\n}\n", "filter(..).next()"));
        // `!(a < b)` → `a >= b` nicht bei Kommazahlen (NaN)
        assert!(!hat("fn f(a: f64, b: f64) -> bool {\n    !(a < b)\n}\n", "can be simplified"));
        assert!(hat("fn f(a: u8, b: u8) -> bool {\n    !(a < b)\n}\n", "can be simplified"));
        assert!(!hat("fn f(v: &mut Vec<u8>) {\n    v.iter_mut().map(|x| *x = 0).count();\n}\n", "won't have an effect"));
        assert!(hat("fn f(v: &mut Vec<u8>) {\n    let n = v.iter().map(|x| x + 1).count();\n}\n", "won't have an effect"));
        // Regel ohne Empfänger: bleibt
        assert!(hat("fn f() {\n    if let Err(_) = g() {\n    }\n}\n", "redundant pattern matching"));
        // durch Arc hindurch, und eigener Typ mit `is_empty`
        assert!(hat("use std::sync::Arc;\nfn f(v: Arc<Vec<u8>>) -> bool {\n    v.len() == 0\n}\n", "length comparison"));
        assert!(hat("struct P;\nimpl P {\n    fn len(&self) -> usize { 0 }\n    fn is_empty(&self) -> bool { true }\n}\nfn f(p: &P) -> bool {\n    p.len() == 0\n}\n", "length comparison"));
        assert!(!hat("struct P;\nimpl P {\n    fn len(&self) -> usize { 0 }\n}\nfn f(p: &P) -> bool {\n    p.len() == 0\n}\n", "length comparison"));
        // Konstante als Empfänger
        assert!(hat("const N: usize = 8;\nfn f() -> usize {\n    1 * N\n}\n", "no effect"));
        // `x + 0`: Zahl sicher
        assert!(hat("fn f() {\n    let a = 5;\n    let b = a + 0;\n}\n", "no effect"));
        assert!(!hat("fn f(a: Punkt) {\n    let b = a + 0;\n}\n", "no effect"));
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
        let bei = |wort: &str| wort_erklaerung(&w, datei, None, datei[..datei.find(wort).unwrap()].chars().count() + 1);
        assert_eq!(bei("push").map(|(n, t)| (n, t.starts_with(".push(): "))), Some((2, true)));
        assert_eq!(bei("main"), Some((0, "fn main: definiert die Funktion `main`".to_owned())));
        assert!(bei("1);").is_none(), "Zahlen erklärt man nicht");
        // Typ unbekannt, `push` gibt es bei Vec und BinaryHeap: nicht raten
        let datei = "fn main() {\n    let mut v = hole();\n    v.push(1);\n}\n";
        let (_, text) = wort_erklaerung(&w, datei, None, datei[..datei.find("push").unwrap()].chars().count() + 1).unwrap();
        assert!(text.contains("nicht sicher") && text.contains("Vec") && text.contains("BinaryHeap"), "{text}");
        // sicher ein BinaryHeap: dessen Text
        let datei = "use std::collections::BinaryHeap;\nfn main(h: &mut BinaryHeap<u8>) {\n    h.push(1);\n}\n";
        let (_, text) = wort_erklaerung(&w, datei, None, datei[..datei.find("push").unwrap()].chars().count() + 1).unwrap();
        assert_eq!(text, ".push(): fügt Element hinzu");
    }

    #[test]
    fn vorschlag_mit_der_maus() {
        let mut t = "v.pu\nweiter".to_owned();
        assert_eq!(vorschlag_einsetzen(&mut t, 4, "push_str", true), 11);
        assert_eq!(t, "v.push_str()\nweiter");
        let mut t = "größe.le".to_owned();
        assert_eq!(vorschlag_einsetzen(&mut t, 8, "len", true), 10);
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
        assert_eq!(kandidaten("u64"), ["usize"]);
        assert_eq!(kandidaten("&char"), ["char"]);
        assert_eq!(kandidaten("f32"), ["f64"]);
        // unsichere Zahl oder Zahl nur als Element: kein Zahlen-Text
        assert!(kandidaten("{Ganzzahl}").iter().all(|k| !["i32", "u8", "usize"].contains(&k.as_str())));
        assert!(kandidaten("Vec<u8>").iter().all(|k| k != "u8"));
    }

    #[test]
    fn schleife_nur_zum_indizieren() {
        let m = |t: &str| nach_filter(t, "").iter().filter(|p| p.contains("only used to index")).count();
        assert_eq!(m("fn f(v: &[i32]) {\n    for i in 0..v.len() {\n        s += v[i];\n    }\n}"), 1);
        // `i` oder `v` auch anders benutzt, oder anderes Array: keine Meldung
        assert_eq!(m("fn f(v: &[i32]) {\n    for i in 0..v.len() {\n        println!(\"{}\", i);\n        s += v[i];\n    }\n}"), 0);
        assert_eq!(m("fn f(v: &[i32]) {\n    for i in 0..v.len() {\n        s += w[i];\n    }\n}"), 0);
        assert_eq!(m("fn f(v: &mut Vec<i32>) {\n    for i in 0..v.len() {\n        v.push(v[i]);\n    }\n}"), 0);
        assert_eq!(m("struct S {\n    v: Vec<u8>,\n}\nimpl S {\n    fn f(&self) {\n        for i in 0..self.v.len() {\n            s += self.v[i];\n        }\n    }\n}"), 1);
        assert_eq!(m("fn f() {\n    let mut v = vec![1, 2];\n    for i in 0..v.len() {\n        v[i] += 1;\n    }\n}"), 1);
        // eigener Typ (z. B. indexmap::Slice) oder unbekannter Typ: keine Meldung
        assert_eq!(m("fn f(slice: &mut Slice<i32, i32>) {\n    for i in 0..slice.len() {\n        slice[i] += 1;\n    }\n}"), 0);
        assert_eq!(m("fn f<T>(v: T) {\n    for i in 0..v.len() {\n        s += v[i];\n    }\n}"), 0);
        // `self` außerhalb eines `impl`: Typ unbekannt
        assert_eq!(m("struct S {\n    v: Vec<u8>,\n}\nfn f(&self) {\n    for i in 0..self.v.len() {\n        s += self.v[i];\n    }\n}"), 0);
        assert_eq!(crate::analyse::deutsch("the loop variable `i` is only used to index `v`").unwrap(), "Die Schleife zählt `i` nur, um `v` durchzugehen: direkt über die Elemente laufen");
    }
}
