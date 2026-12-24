//! syntax-check: kurze Fehlerliste für Menschen und KI-Modelle.
//! Statt hunderter Zeilen Compiler-Ausgabe kommt eine Zeile pro Problem: Datei:Zeile:Spalte, Art, Meldung, Lösung,
//! darunter die betroffene Codezeile. So muss eine KI die Datei zum Reparieren nicht erst lesen.
//!
//!   syntax-check [ordner] [--fix] [--en] [--clippy]
//!   syntax-check --erklaer datei:zeile   (oder datei:von-bis) erklärt Code, ohne Doku zu lesen; --explain geht auch
//!   --fix      sichere Korrekturen von Rust selbst einsetzen, danach nur noch zeigen, was übrig ist
//!   --en       alles auf Englisch: Original-Meldungen und Erklärungen
//!   --clippy   Clippy statt der eigenen Stil-Regeln (muss installiert sein, findet mehr)
//!   --mcp      als MCP-Server laufen (für Claude Code, Codex …), Werkzeuge rust_check und rust_explain
//!
//! Exit-Code: 0 = keine Fehler, 1 = Fehler gefunden, 2 = Prüfen ging nicht.
#![allow(dead_code)] // backend.rs wird mit der Oberfläche geteilt, hier brauchen wir nur einen Teil

#[path = "../analyse.rs"]
mod analyse;
#[path = "../backend.rs"]
mod backend;
#[cfg(mcp)]
#[path = "../mcp.rs"]
mod mcp;
#[cfg(neu)]
#[path = "../neu.rs"]
mod neu;

use backend::{Msg, Problem};
use std::path::{Path, PathBuf};

const HILFE: &str = "syntax-check [ordner] [--fix] [--en] [--clippy]\nKurze Fehlerliste eines Rust-Projekts, eine Zeile pro Problem.\n--fix setzt sichere Korrekturen selbst ein.\n\nsyntax-check --erklaer datei:zeile [--en]   oder   datei:von-bis\nErklärt, was der Code dort tut (--en: auf Englisch).\n\nsyntax-check --mcp   als MCP-Server für Claude Code oder Codex";
const HILFE_EN: &str = "syntax-check [folder] [--fix] [--en] [--clippy]\nShort error list for a Rust project, one line per problem.\n--fix applies safe fixes by itself.\n\nsyntax-check --explain file:line --en   or   file:from-to\nExplains what the code does there (--en: in English).\n\nsyntax-check --mcp   as an MCP server for Claude Code or Codex";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    #[cfg(mcp)]
    if args.iter().any(|a| a == "--mcp") {
        mcp::server();
        return;
    }
    let english = args.iter().any(|a| a == "--en");
    if args.iter().any(|a| a == "-h" || a == "--help") {
        println!("{}", if english { HILFE_EN } else { HILFE });
        return;
    }
    if let Some(i) = args.iter().position(|a| a == "--erklaer" || a == "--explain") {
        let Some(ziel) = args.get(i + 1).filter(|z| !z.starts_with("--")) else {
            println!("{}", if english { "--explain needs file:line, e.g. src/main.rs:12 or src/main.rs:10-20" } else { "--erklaer braucht datei:zeile, z. B. src/main.rs:12 oder src/main.rs:10-20" });
            std::process::exit(2);
        };
        match erklaeren(ziel, &analyse::Wissen::standard_ordner(), english) {
            Ok(text) => print!("{text}"),
            Err(e) => {
                println!("{e}");
                std::process::exit(2);
            }
        }
        return;
    }
    let use_clippy = args.iter().any(|a| a == "--clippy");
    let fix = args.iter().any(|a| a == "--fix");
    let root = args.iter().find(|a| !a.starts_with("--")).map_or_else(|| PathBuf::from("."), PathBuf::from);
    if !root.join("Cargo.toml").exists() {
        println!("Kein Cargo-Projekt: {} (Cargo.toml fehlt)", root.display());
        std::process::exit(2);
    }
    let clippy = use_clippy && backend::has_clippy();
    let mut problems = check(&root, clippy);
    if fix {
        // mehrere Runden: eine Korrektur kann die nächste möglich machen, z. B. `if x.len() > 0 { true } else { false }`
        // Sicherheitsnetz: hat eine geänderte Datei mehr Fehler als ganz am Anfang, kommt ihr Original zurück.
        // So lange prüfen, bis alles stabil ist: ein Fehler in lib.rs versteckt sonst Fehler in den Tests.
        let basis = problems.clone();
        let stufe = backend::fruehste_stufe(&basis);
        let fehler = |ps: &[Problem], path: &str| ps.iter().filter(|p| p.path == path && backend::zaehlt(p, stufe)).count();
        let mut original: std::collections::HashMap<String, (String, bool, usize)> = std::collections::HashMap::new();
        let mut gesperrt = std::collections::HashSet::new();
        let mut zurueck = 0;
        for _ in 0..5 {
            let geaendert = fix_sure(&root, &problems, &gesperrt);
            if geaendert.is_empty() {
                break;
            }
            for (path, alt, crlf, k) in geaendert {
                original.entry(path).or_insert((alt, crlf, 0)).2 += k;
            }
            problems = check(&root, clippy);
            loop {
                let schlecht: Vec<String> = original.keys().filter(|p| fehler(&problems, p) > fehler(&basis, p)).cloned().collect();
                if schlecht.is_empty() {
                    break;
                }
                for path in schlecht {
                    let (alt, crlf, k) = original.remove(&path).unwrap();
                    if backend::save(&root, &path, &alt, crlf).is_ok() {
                        zurueck += k;
                    }
                    gesperrt.insert(path);
                }
                problems = check(&root, clippy);
            }
        }
        let n: usize = original.values().map(|(_, _, k)| k).sum();
        if n > 0 {
            let wort = match (english, n) {
                (true, 1) => "fix applied",
                (true, _) => "fixes applied",
                (false, 1) => "Korrektur eingesetzt",
                (false, _) => "Korrekturen eingesetzt",
            };
            println!("{n} {wort} {}", if english { "automatically." } else { "von Syntax selbst." });
        }
        if zurueck > 0 {
            if english {
                println!("{zurueck} fix(es) undone: they would have caused new errors.");
            } else {
                println!("{zurueck} {} zurückgenommen: sie hätten neue Fehler gemacht.", if zurueck == 1 { "Korrektur" } else { "Korrekturen" });
            }
        }
    }
    // jede Datei nur einmal lesen: bei vielen Meldungen in einer großen Datei wird es sonst quadratisch langsam
    let dateien = std::cell::RefCell::new(std::collections::HashMap::<String, Option<Vec<String>>>::new());
    let lies = |path: &str, a: usize, b: usize| {
        let mut cache = dateien.borrow_mut();
        let zeilen = cache.entry(path.to_owned()).or_insert_with(|| {
            std::fs::read_to_string(root.join(path)).ok().map(|t| t.lines().map(str::to_owned).collect())
        });
        Some(zeilen.as_ref()?.iter().skip(a).take(b - a + 1).cloned().collect())
    };
    // Fehlercodes kurz auf Deutsch erklären, wenn der Rust-Wissen-Vault da ist
    let wissen = (!english).then(|| analyse::Wissen::laden(&analyse::Wissen::standard_ordner()).ok()).flatten();
    let erklaere = |code: &str| wissen.as_ref()?.fehlercode(code).map(|(kurz, _)| kurz.to_owned());
    let text = kompakt(&problems, english, lies, erklaere);
    print!("{text}");
    if problems.iter().any(|p| p.is_error && p.path == backend::CARGO_TOML) {
        // cargo kam nicht durch (kein Rust, kaputte Cargo.toml …): der Code ist nicht geprüft
        println!("{}", if english { "Not checked: cargo failed." } else { "Nicht geprüft: cargo ist gescheitert." });
        std::process::exit(2);
    }
    std::process::exit(if problems.iter().any(|p| p.is_error) { 1 } else { 0 });
}

/// "src/main.rs:12" oder "src/main.rs:10-20": jede Zeile mit ihren Hinweisen, bei mehreren Zeilen dazu ein Satz zum Block.
fn erklaeren(ziel: &str, db: &Path, en: bool) -> Result<String, String> {
    let t = |de: String, englisch: String| if en { englisch } else { de };
    let (datei, bereich) = ziel.rsplit_once(':').ok_or_else(|| t("Format: datei:zeile oder datei:von-bis".into(), "Format: file:line or file:from-to".into()))?;
    let zahl = |s: &str| s.trim().parse::<usize>().ok().filter(|&n| n > 0).ok_or_else(|| t(format!("keine Zeilennummer: {s}"), format!("not a line number: {s}")));
    let (von, bis) = match bereich.split_once('-') {
        Some((a, b)) => (zahl(a)?, zahl(b)?),
        None => (zahl(bereich)?, zahl(bereich)?),
    };
    let text = std::fs::read_to_string(datei).map_err(|e| format!("{datei}: {e}"))?;
    let alle: Vec<&str> = text.lines().collect();
    if von > bis {
        return Err(t(format!("Bereich rückwärts: {von}-{bis}, gemeint ist wohl {bis}-{von}"), format!("range is backwards: {von}-{bis}, did you mean {bis}-{von}")));
    }
    if bis > alle.len() {
        return Err(t(format!("{datei} hat nur {} Zeilen", alle.len()), format!("{datei} has only {} lines", alle.len())));
    }
    let mut w = analyse::Wissen::laden(db).map_err(|e| t(format!("Datenbank fehlt ({}): {e}", db.display()), format!("database missing ({}): {e}", db.display())))?;
    w.englisch = en;
    // Projekt der Datei: Typen aus den anderen Dateien zählen mit
    let voll = std::path::absolute(datei).unwrap_or_default();
    let root = voll.ancestors().skip(1).find(|d| d.join("Cargo.toml").is_file());
    let rel = root.and_then(|r| voll.strip_prefix(r).ok()).map(|p| p.to_string_lossy().replace('\\', "/")).unwrap_or_default();
    let ort = root.map(|r| (r, rel.as_str()));
    let zeilen = &alle[von - 1..bis];
    let mut out = String::new();
    let mut hinweise = Vec::new();
    for (k, line) in zeilen.iter().enumerate() {
        if line.trim().chars().all(|c| "{}();".contains(c) || c.is_whitespace()) {
            continue; // leer oder nur Klammern: nichts zu erklären
        }
        out += &format!("{}:{}  {}\n", datei, von + k, line.trim());
        for h in w.zeile_in(line, &text, ort) {
            out += &format!("    {}: {}\n", h.code, h.text);
            hinweise.push(h);
        }
    }
    if zeilen.len() > 1 {
        if let Some(satz) = w.block_aus(&hinweise) {
            out += &format!("{}: {satz}\n", if en { "Together" } else { "Zusammen" });
        }
    }
    Ok(out)
}

fn check(root: &Path, clippy: bool) -> Vec<Problem> {
    let (tx, rx) = std::sync::mpsc::channel();
    backend::cargo_check(root.to_path_buf(), clippy, tx, std::sync::Arc::new(|| {}));
    match rx.recv() {
        Ok(Msg::Check(problems, _)) => problems,
        _ => std::process::exit(2),
    }
}

/// Setzt pro Problem die erste sichere Korrektur ein (rustc: "MachineApplicable") und speichert.
/// Gibt je geänderter Datei zurück: Pfad, alter Text, CRLF, Anzahl Korrekturen.
fn fix_sure(root: &Path, problems: &[Problem], gesperrt: &std::collections::HashSet<String>) -> Vec<(String, String, bool, usize)> {
    let mut fixes: Vec<backend::Fix> = problems.iter().filter(|p| !gesperrt.contains(&p.path)).filter_map(|p| p.fixes.iter().find(|f| f.sure)).cloned().collect();
    backend::doppelte_fixes_weg(&mut fixes);
    let mut paths: Vec<&str> = fixes.iter().flat_map(|f| f.edits.iter().map(|e| e.path.as_str())).collect();
    paths.sort_unstable();
    paths.dedup();
    let mut out = Vec::new();
    for path in paths {
        let Some((text, crlf)) = backend::read_text(&root.join(path)) else { continue };
        let edits: Vec<&backend::Edit> = fixes.iter().flat_map(|f| &f.edits).filter(|e| e.path == path).collect();
        let new = backend::apply_edits(&text, &edits);
        if new != text && backend::save(root, path, &new, crlf).is_ok() {
            let k = fixes.iter().filter(|f| f.edits.iter().any(|e| e.path == path)).count();
            out.push((path.to_owned(), text, crlf, k));
        }
    }
    out
}

/// Eine Zeile pro Problem, gleiche Meldungen nur einmal, am Ende die Summe.
/// Mehr Codezeilen pro Problem zeigen wir nicht: lange Fehlerstellen werden in der Mitte gekürzt.
const MAX_CODE: usize = 8;

fn kompakt(problems: &[Problem], english: bool, code: impl Fn(&str, usize, usize) -> Option<Vec<String>>, erklaere: impl Fn(&str) -> Option<String>) -> String {
    let tr = |s: &str| if english { analyse::englisch(s) } else { analyse::deutsch(s).unwrap_or_else(|| s.to_owned()) };
    let mut lines: Vec<String> = Vec::new();
    let mut schon = std::collections::HashSet::new(); // gleiche Meldung nur einmal, ohne die Liste jedes Mal zu durchsuchen
    let (mut e, mut w) = (0, 0);
    // Fehler zuerst: die sind wichtiger als Warnungen
    for p in problems.iter().filter(|p| p.is_error).chain(problems.iter().filter(|p| !p.is_error)) {
        let art = match (p.is_error, english) {
            (true, false) => "Fehler",
            (false, false) => "Warnung",
            (true, true) => "error",
            (false, true) => "warning",
        };
        let col = if p.cols.start == usize::MAX { String::new() } else { format!(":{}", p.cols.start + 1) };
        let mut line = format!("{}:{}{col} {art}: {}", p.path, p.line + 1, tr(&p.msg));
        if let Some(h) = p.help.first() {
            line += &format!(" | {}: {}", if english { "fix" } else { "Lösung" }, tr(h));
        }
        if schon.insert(line.clone()) {
            lines.push(line);
            if let Some((c, satz)) = p.code.as_deref().and_then(|c| Some((c, erklaere(c)?))) {
                lines.push(format!("    {c}: {satz}"));
            }
            // Betroffene Codezeilen eingerückt darunter; bei mehreren Zeilen mit Zeilennummer
            let code_lines = code(&p.path, p.line, p.end).unwrap_or_default();
            let n = code_lines.len();
            for (k, c) in code_lines.iter().enumerate() {
                if n > MAX_CODE && k == MAX_CODE / 2 {
                    lines.push(format!("    … {} Zeilen …", n - MAX_CODE));
                }
                if n > MAX_CODE && k >= MAX_CODE / 2 && k < n - MAX_CODE / 2 {
                    continue;
                }
                // sehr lange Zeilen kürzen, damit es kurz bleibt
                let c: String = c.trim_end().chars().take(160).collect();
                if n == 1 {
                    lines.push(format!("    {}", c.trim_start()));
                } else {
                    lines.push(format!("    {:>4}| {c}", p.line + k + 1));
                }
            }
            if p.is_error { e += 1 } else { w += 1 }
        }
    }
    let summe = match (english, e + w) {
        (false, 0) => "Keine Probleme.".to_owned(),
        (true, 0) => "No problems.".to_owned(),
        (false, _) => format!("{e} Fehler, {w} {}.", if w == 1 { "Warnung" } else { "Warnungen" }),
        (true, _) => format!("{e} {}, {w} {}.", if e == 1 { "error" } else { "errors" }, if w == 1 { "warning" } else { "warnings" }),
    };
    lines.push(summe);
    lines.join("\n") + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn erklaert_zeilen() {
        let dir = std::env::temp_dir().join("syntax-check-erklaer");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("methoden.json"), r#"[{"id":"std::vec::Vec::push","typ":"Vec","name":"push","wirkung":"fügt ein Element hinten an","doku":"Appends an element.","kategorie":"hinzufuegen"}]"#).unwrap();
        std::fs::write(dir.join("syntax.json"), "[]").unwrap();
        let datei = dir.join("main.rs");
        std::fs::write(&datei, "fn main(v: &mut Vec<u8>) {\n    for x in 0..3 {\n        v.push(x);\n    }\n}\n").unwrap();
        let d = datei.display();
        let out = erklaeren(&format!("{d}:2-3"), &dir, false).unwrap();
        assert!(out.contains(":2  for x in 0..3 {\n    for: wiederholt den Block für jedes Element"), "{out}");
        assert!(out.contains(".push(): fügt ein Element hinten an"), "{out}");
        let out = erklaeren(&format!("{d}:2-3"), &dir, true).unwrap();
        assert!(out.contains("for: repeats the block for every element") && out.contains("Appends an element.") && out.contains("Together: This block adds elements."), "{out}");
        assert!(erklaeren(&format!("{d}:9"), &dir, false).unwrap_err().contains("nur 5 Zeilen"));
        assert!(erklaeren(&format!("{d}:x"), &dir, false).is_err());
        assert!(erklaeren(&format!("{d}:3-2"), &dir, false).unwrap_err().contains("rückwärts"));
    }

    fn p(line: usize, msg: &str, help: &[&str], is_error: bool) -> Problem {
        Problem { path: "src/main.rs".into(), line, end: line, cols: 8..13, msg: msg.into(), help: help.iter().map(|h| h.to_string()).collect(), is_error, fixes: Vec::new(), code: None }
    }

    #[test]
    fn kurze_liste() {
        let probs = [
            p(1, "variable `Name` should have a snake case name", &["convert the identifier to snake case: `name`"], false),
            p(3, "mismatched types", &[], true),
            p(3, "mismatched types", &[], true),
        ];
        assert_eq!(
            kompakt(&probs, false, |_, a, _| (a == 3).then(|| vec!["    let x: i32 = \"hallo\";".into()]), |_| None),
            "src/main.rs:4:9 Fehler: Die Typen passen nicht zusammen\n    let x: i32 = \"hallo\";\n\
             src/main.rs:2:9 Warnung: Variable `Name` sollte klein_mit_unterstrich heißen | Lösung: so schreiben: `name`\n\
             1 Fehler, 1 Warnung.\n"
        );
        assert!(kompakt(&probs, true, |_, _, _| None, |_| None).starts_with("src/main.rs:4:9 error: mismatched types\n"));
        assert_eq!(kompakt(&[], false, |_, _, _| None, |_| None), "Keine Probleme.\n");
        // Fehlercode bekommt eine Zeile Erklärung unter die Meldung
        let mut e = p(2, "use of moved value: `v`", &[], true);
        e.code = Some("E0382".into());
        let out = kompakt(&[e], false, |_, _, _| None, |c| (c == "E0382").then(|| "Wert nach dem Verschieben benutzt.".into()));
        assert_eq!(out.lines().nth(1), Some("    E0382: Wert nach dem Verschieben benutzt."));
    }

    #[test]
    fn mehrzeilig() {
        let mut fehler = p(9, "mismatched types", &[], true);
        fehler.end = 11;
        let code = |_: &str, a: usize, b: usize| Some((a..=b).map(|n| format!("    zeile{n}")).collect());
        assert_eq!(
            kompakt(&[fehler], false, code, |_| None),
            "src/main.rs:10:9 Fehler: Die Typen passen nicht zusammen\n      10|     zeile9\n      11|     zeile10\n      12|     zeile11\n1 Fehler, 0 Warnungen.\n"
        );
        let mut lang = p(0, "mismatched types", &[], true);
        lang.end = 19;
        let out = kompakt(&[lang], false, code, |_| None);
        assert_eq!(out.lines().count(), 1 + 8 + 1 + 1, "8 Zeilen Code, eine Kürzung, eine Summe");
        assert!(out.contains("… 12 Zeilen …") && out.contains("  20|") && !out.contains("   5|"));
    }
}
