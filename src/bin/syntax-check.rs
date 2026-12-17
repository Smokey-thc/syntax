//! syntax-check: kurze Fehlerliste für Menschen und KI-Modelle.
//! Statt hunderter Zeilen Compiler-Ausgabe kommt eine Zeile pro Problem: Datei:Zeile:Spalte, Art, Meldung, Lösung,
//! darunter die betroffene Codezeile. So muss eine KI die Datei zum Reparieren nicht erst lesen.
//!
//!   syntax-check [ordner] [--fix] [--en] [--clippy]
//!   --fix      sichere Korrekturen von Rust selbst einsetzen, danach nur noch zeigen, was übrig ist
//!   --en       Original-Meldungen auf Englisch statt Deutsch
//!   --clippy   Clippy statt der eigenen Stil-Regeln (muss installiert sein, findet mehr)
//!
//! Exit-Code: 0 = keine Fehler, 1 = Fehler gefunden, 2 = Prüfen ging nicht.
#![allow(dead_code)] // backend.rs wird mit der Oberfläche geteilt, hier brauchen wir nur einen Teil

#[path = "../analyse.rs"]
mod analyse;
#[path = "../backend.rs"]
mod backend;

use backend::{Msg, Problem};
use std::path::{Path, PathBuf};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "-h" || a == "--help") {
        println!("syntax-check [ordner] [--fix] [--en] [--clippy]\nKurze Fehlerliste eines Rust-Projekts, eine Zeile pro Problem.\n--fix setzt sichere Korrekturen selbst ein.");
        return;
    }
    let english = args.iter().any(|a| a == "--en");
    let use_clippy = args.iter().any(|a| a == "--clippy");
    let fix = args.iter().any(|a| a == "--fix");
    let root = args.iter().find(|a| !a.starts_with("--")).map_or_else(|| PathBuf::from("."), PathBuf::from);
    if !root.join("Cargo.toml").exists() {
        println!("Kein Cargo-Projekt: {} (Cargo.toml fehlt)", root.display());
        std::process::exit(2);
    }
    let clippy = use_clippy && backend::has_clippy();
    let (mut problems, mut out) = check(&root, clippy);
    if fix {
        let n = fix_sure(&root, &problems);
        if n > 0 {
            println!("{n} {} {}", if english { "fixes applied" } else { "Korrekturen eingesetzt" }, if english { "automatically." } else { "von Syntax selbst." });
            (problems, out) = check(&root, clippy);
        }
    }
    let lies = |path: &str, a: usize, b: usize| {
        let text = std::fs::read_to_string(root.join(path)).ok()?;
        Some(text.lines().skip(a).take(b - a + 1).map(str::to_owned).collect())
    };
    let text = kompakt(&problems, english, lies);
    if problems.is_empty() && out.iter().any(|l| l.contains("error")) {
        // Kaputte Cargo.toml o. Ä.: dann zählt die rohe Meldung, gekürzt
        for l in out.iter().filter(|l| !l.trim().is_empty()).take(8) {
            println!("{l}");
        }
        std::process::exit(2);
    }
    print!("{text}");
    std::process::exit(if problems.iter().any(|p| p.is_error) { 1 } else { 0 });
}

fn check(root: &Path, clippy: bool) -> (Vec<Problem>, Vec<String>) {
    let (tx, rx) = std::sync::mpsc::channel();
    backend::cargo_check(root.to_path_buf(), clippy, tx, std::sync::Arc::new(|| {}));
    match rx.recv() {
        Ok(Msg::Check(problems, out)) => (problems, out),
        _ => std::process::exit(2),
    }
}

/// Setzt pro Problem die erste sichere Korrektur ein (rustc: "MachineApplicable") und speichert. Gibt die Anzahl zurück.
fn fix_sure(root: &Path, problems: &[Problem]) -> usize {
    let fixes: Vec<&backend::Fix> = problems.iter().filter_map(|p| p.fixes.iter().find(|f| f.sure)).collect();
    let mut paths: Vec<&str> = fixes.iter().flat_map(|f| f.edits.iter().map(|e| e.path.as_str())).collect();
    paths.sort_unstable();
    paths.dedup();
    let mut n = 0;
    for path in paths {
        let Some((text, crlf)) = backend::read_text(&root.join(path)) else { continue };
        let edits: Vec<&backend::Edit> = fixes.iter().flat_map(|f| &f.edits).filter(|e| e.path == path).collect();
        let new = backend::apply_edits(&text, &edits);
        if new != text && backend::save(root, path, &new, crlf).is_ok() {
            n += fixes.iter().filter(|f| f.edits.iter().any(|e| e.path == path)).count();
        }
    }
    n
}

/// Eine Zeile pro Problem, gleiche Meldungen nur einmal, am Ende die Summe.
/// Mehr Codezeilen pro Problem zeigen wir nicht: lange Fehlerstellen werden in der Mitte gekürzt.
const MAX_CODE: usize = 8;

fn kompakt(problems: &[Problem], english: bool, code: impl Fn(&str, usize, usize) -> Option<Vec<String>>) -> String {
    let tr = |s: &str| if english { s.to_owned() } else { analyse::deutsch(s).unwrap_or_else(|| s.to_owned()) };
    let mut lines: Vec<String> = Vec::new();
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
        if !lines.contains(&line) {
            lines.push(line);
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

    fn p(line: usize, msg: &str, help: &[&str], is_error: bool) -> Problem {
        Problem { path: "src/main.rs".into(), line, end: line, cols: 8..13, msg: msg.into(), help: help.iter().map(|h| h.to_string()).collect(), is_error, fixes: Vec::new() }
    }

    #[test]
    fn kurze_liste() {
        let probs = [
            p(1, "variable `Name` should have a snake case name", &["convert the identifier to snake case: `name`"], false),
            p(3, "mismatched types", &[], true),
            p(3, "mismatched types", &[], true),
        ];
        assert_eq!(
            kompakt(&probs, false, |_, a, _| (a == 3).then(|| vec!["    let x: i32 = \"hallo\";".into()])),
            "src/main.rs:4:9 Fehler: Die Typen passen nicht zusammen\n    let x: i32 = \"hallo\";\n\
             src/main.rs:2:9 Warnung: Variable `Name` sollte klein_mit_unterstrich heißen | Lösung: so schreiben: `name`\n\
             1 Fehler, 1 Warnung.\n"
        );
        assert!(kompakt(&probs, true, |_, _, _| None).starts_with("src/main.rs:4:9 error: mismatched types\n"));
        assert_eq!(kompakt(&[], false, |_, _, _| None), "Keine Probleme.\n");
    }

    #[test]
    fn mehrzeilig() {
        let mut fehler = p(9, "mismatched types", &[], true);
        fehler.end = 11;
        let code = |_: &str, a: usize, b: usize| Some((a..=b).map(|n| format!("    zeile{n}")).collect());
        assert_eq!(
            kompakt(&[fehler], false, code),
            "src/main.rs:10:9 Fehler: Die Typen passen nicht zusammen\n      10|     zeile9\n      11|     zeile10\n      12|     zeile11\n1 Fehler, 0 Warnungen.\n"
        );
        let mut lang = p(0, "mismatched types", &[], true);
        lang.end = 19;
        let out = kompakt(&[lang], false, code);
        assert_eq!(out.lines().count(), 1 + 8 + 1 + 1, "8 Zeilen Code, eine Kürzung, eine Summe");
        assert!(out.contains("… 12 Zeilen …") && out.contains("  20|") && !out.contains("   5|"));
    }
}
