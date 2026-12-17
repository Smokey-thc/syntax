//! Alles Neue seit dem 17.12.2026 an einer Stelle. Datei löschen = Syntax baut wieder wie vorher
//! (build.rs schaltet `cfg(neu)` nur ein, wenn diese Datei da ist).

use crate::analyse::{meldung, Lints};
use crate::backend::{Edit, Fix, Problem};
use regex::Regex;
use std::sync::LazyLock;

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

/// Stil-Meldungen mit Blick aufs ganze Projekt prüfen: Typen stehen oft in einer anderen Datei.
/// `texte`: (Pfad, Inhalt) aller .rs-Dateien.
pub fn projekt(out: &mut Vec<Problem>, texte: &[(String, String)]) {
    // Sammlungen ohne `.to_vec()`: `x.iter().cloned().collect::<Vec<_>>()` muss dort so bleiben
    static NICHT_SLICE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(\w+)\s*(?::\s*(?:&\s*(?:mut\s+)?)?(?:[\w:]+::)?|=\s*(?:[\w:]+::)?)(?:VecDeque|HashSet|BTreeSet|HashMap|BTreeMap|LinkedList|BinaryHeap|IndexMap|IndexSet)\b").unwrap()
    });
    let namen: std::collections::HashSet<&str> = texte.iter().flat_map(|(_, t)| NICHT_SLICE.captures_iter(t).map(|c| c.get(1).unwrap().as_str())).collect();
    out.retain(|p| {
        if p.msg != "called `iter().cloned().collect()` on a slice to create a `Vec`" {
            return true;
        }
        let Some(zeile) = texte.iter().find(|(pfad, _)| *pfad == p.path).and_then(|(_, t)| t.lines().nth(p.line)) else { return true };
        let davor: String = zeile.chars().take(p.cols.start).collect();
        let name = davor.rsplit(|z: char| !z.is_alphanumeric() && z != '_').next().unwrap_or("");
        !namen.contains(name)
    });
}

/// Deutsche Texte für die Meldungen oben.
pub fn deutsch(msg: &str) -> Option<String> {
    static MUSTER: LazyLock<Vec<(Regex, &str)>> = LazyLock::new(|| {
        [(r"^the loop variable `(.+)` is only used to index `(.+)`$", "Die Schleife zählt `$1` nur, um `$2` durchzugehen: direkt über die Elemente laufen")]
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
