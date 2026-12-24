//! Alles, was Syntax mit der Platte, Git, Cargo und der Shell macht. Hier ist kein egui drin.

use std::io::{Read, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::Sender;
use std::sync::Arc;

/// Weckt die Oberfläche auf, wenn ein Hintergrund-Thread etwas geschickt hat.
pub type Wake = Arc<dyn Fn() + Send + Sync>;

/// Nachrichten von Hintergrund-Threads an die Oberfläche.
pub enum Msg {
    /// Ausgabe eines Terminal-Befehls, wie sie kommt: (0 = stdout, 1 = stderr, Stück)
    Text(usize, String),
    Done(Option<i32>),
    Check(Vec<Problem>, Vec<String>),
    /// Ein Sprach-Plugin hat eine Datei geprüft: (Pfad, geprüfter Text, Probleme)
    Plugin(String, String, Vec<Problem>),
    /// Ein Plugin wurde geladen oder aktualisiert
    PluginDa,
    Loaded(Vec<(String, String, bool)>), // alle Dateien des Ordners, der gerade geöffnet wurde
    Git(Option<Vec<(String, char, bool)>>), // Ergebnis von `git_status`
    Changed(Vec<(String, String, bool)>), // (Pfad, Text, crlf) von Dateien, die sich auf der Platte geändert haben
    #[cfg(neu)]
    Gone(Vec<String>), // Pfade von Dateien, die außerhalb gelöscht wurden
}

#[derive(Clone)]
pub struct Problem {
    pub path: String,
    pub line: usize, // ab 0 gezählt
    pub end: usize,  // letzte Zeile des Fehlers (gleich line, wenn einzeilig)
    pub cols: std::ops::Range<usize>, // markierte Zeichen in der Zeile, ab 0
    pub msg: String,
    pub help: Vec<String>, // was rustc zum Ändern vorschlägt
    pub is_error: bool,
    pub fixes: Vec<Fix>, // Korrekturen, die Syntax selbst einsetzen kann
    pub code: Option<String>, // Fehlercode von rustc, z. B. "E0382"
}

/// Eine Korrektur von rustc/clippy: ein oder mehrere Textersetzungen.
#[derive(Clone, Debug, PartialEq)]
pub struct Fix {
    pub label: String,
    pub sure: bool, // rustc sagt "MachineApplicable": darf ohne Nachfrage angewendet werden
    pub edits: Vec<Edit>,
}

/// Ersetzt im Text von (line, col) bis (end_line, end_col); alles ab 0, Spalten in Zeichen.
#[derive(Clone, Debug, PartialEq)]
pub struct Edit {
    pub path: String,
    pub line: usize,
    pub col: usize,
    pub end_line: usize,
    pub end_col: usize,
    pub text: String,
}

/// Fehler, die erst der Borrow-Checker findet: er läuft nur, wenn in der Funktion sonst alles stimmt
const AUSLEIHE: [&str; 20] = [
    "E0373", "E0381", "E0382", "E0384", "E0499", "E0502", "E0503", "E0505", "E0506", "E0507", "E0509", "E0515", "E0521", "E0594", "E0596", "E0597", "E0621", "E0713", "E0716",
    "E0712",
];

/// In welchem Schritt rustc einen Fehler findet. Ein früher Fehler verdeckt die späteren.
fn stufe(p: &Problem) -> u8 {
    const SCHREIBWEISE: [&str; 8] = ["expected ", "unexpected ", "missing ", "mismatched closing", "this file contains an un", "unknown start of token", "unterminated ", "invalid "];
    match p.code.as_deref() {
        None if SCHREIBWEISE.iter().any(|s| p.msg.starts_with(s)) => 0,
        Some("E0405" | "E0412" | "E0422" | "E0423" | "E0425" | "E0432" | "E0433") => 1,
        Some(c) if AUSLEIHE.contains(&c) => 3,
        _ => 2,
    }
}

/// Früheste Stufe mit einem Fehler: alles danach kann rustc bisher verschwiegen haben.
pub fn fruehste_stufe(problems: &[Problem]) -> u8 {
    problems.iter().filter(|p| p.is_error).map(stufe).min().unwrap_or(3)
}

/// Zählt dieser Fehler gegen eine Korrektur? Nicht, wenn er vorher nur verdeckt war oder Syntax ihn gleich mit behebt.
pub fn zaehlt(p: &Problem, bis_stufe: u8) -> bool {
    p.is_error && stufe(p) <= bis_stufe && folge_fix(p).is_none()
}

/// Folge davon, dass etwas jetzt `&mut` ist: der Aufruf braucht auch `&mut`, die Variable `let mut`.
pub fn folge_fix(p: &Problem) -> Option<&Fix> {
    p.fixes.iter().find(|f| f.sure && (p.code.as_deref() == Some("E0596") || f.label == MUT_AUFRUF))
}

pub const MUT_AUFRUF: &str = "`&` → `&mut`";

/// Dieselbe Korrektur aus zwei Meldungen nur einmal, sonst stünde da `let mut mut x`
pub fn doppelte_fixes_weg(fixes: &mut Vec<Fix>) {
    let mut schon: Vec<Vec<Edit>> = Vec::new();
    fixes.retain(|f| !schon.contains(&f.edits) && { schon.push(f.edits.clone()); true });
}

/// Wendet Ersetzungen auf einen Text (Zeilen mit \n) an. Überlappende werden übersprungen,
/// so landen bei Alternativen ("eins von diesen") nicht alle gleichzeitig im Code.
pub fn apply_edits(text: &str, edits: &[&Edit]) -> String {
    let starts: Vec<usize> = std::iter::once(0).chain(text.match_indices('\n').map(|(i, _)| i + 1)).collect();
    let byte = |line: usize, col: usize| -> Option<usize> {
        let s = *starts.get(line)?;
        let end = starts.get(line + 1).map_or(text.len(), |e| e - 1);
        let rest = &text[s..end];
        Some(s + rest.char_indices().nth(col).map_or(rest.len(), |(i, _)| i))
    };
    let mut spans: Vec<(usize, usize, &str)> =
        edits.iter().filter_map(|e| Some((byte(e.line, e.col)?, byte(e.end_line, e.end_col)?, e.text.as_str()))).collect();
    spans.sort_by_key(|s| (s.0, s.1));
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (a, b, t) in spans {
        if a < at || b < a {
            continue; // überlappt mit der vorigen Ersetzung
        }
        out.push_str(&text[at..a]);
        out.push_str(t);
        at = b;
    }
    out.push_str(&text[at..]);
    out
}

/// Ein Programm ohne aufblitzendes Konsolenfenster.
pub fn command(prog: &str) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(prog);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    c
}

/// Formatiert `text` mit rustfmt, wie `cargo fmt` es mit der Datei `pfad` täte. None: der Code hat Syntaxfehler.
pub fn formatieren(pfad: &Path, text: &str) -> std::io::Result<Option<String>> {
    let ordner = pfad.parent().filter(|p| p.is_dir()).unwrap_or(Path::new("."));
    // Ordner der Datei: von dort aus sucht rustfmt die rustfmt.toml
    let mut kind = command("rustfmt")
        .args(["--edition", &edition(pfad), "--emit", "stdout"])
        .current_dir(ordner)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    // eigener Thread: bei großen Dateien warten sonst beide Seiten auf eine volle Leitung
    let (mut rein, inhalt) = (kind.stdin.take(), text.to_owned());
    let schreiben = std::thread::spawn(move || rein.as_mut().map(|r| r.write_all(inhalt.as_bytes())));
    let out = kind.wait_with_output()?;
    let _ = schreiben.join();
    let neu = String::from_utf8(out.stdout).unwrap_or_default().replace("\r\n", "\n");
    Ok((out.status.success() && neu.trim().is_empty() == text.trim().is_empty()).then_some(neu))
}

/// Rust-Edition der nächsten Cargo.toml über `pfad`; `edition.workspace = true` steht eine Cargo.toml weiter oben
fn edition(pfad: &Path) -> String {
    for toml in pfad.ancestors().skip(1).filter_map(|d| std::fs::read_to_string(d.join("Cargo.toml")).ok()) {
        let zeile = toml.lines().map(|z| z.split('#').next().unwrap_or("").replace([' ', '\t'], "")).find(|z| z.starts_with("edition"));
        match zeile.as_deref().and_then(|z| z.strip_prefix("edition=")) {
            Some(e) => return e.trim_matches(['"', '\'']).to_owned(),
            None if zeile.is_some() => {}
            None => break,
        }
    }
    "2015".to_owned() // ohne Angabe gilt bei cargo 2015
}

// ───────────────────────── Dateien ─────────────────────────

const SKIP_DIRS: &[&str] = &[".git", "target", "node_modules", "__pycache__", ".venv", "venv"];
const MAX_FILE: u64 = 2 * 1024 * 1024;
const MAX_FILES: usize = 10_000;
/// Endung der Zwischendatei beim Speichern
const TMP: &str = ".syntax-tmp";

/// `f` für alle Teile auf mehreren Kernen, Ergebnisse in derselben Reihenfolge
pub fn parallel<T: Sync, R: Send>(teile: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    // ein Kern bleibt frei, sonst ruckelt das Fenster
    let kerne = std::thread::available_parallelism().map_or(4, |n| n.get()) - 1;
    if kerne < 2 || teile.len() < 32 {
        return teile.iter().map(f).collect();
    }
    let naechster = std::sync::atomic::AtomicUsize::new(0);
    let mut out: Vec<(usize, R)> = std::thread::scope(|s| {
        let laeufer: Vec<_> = (0..kerne)
            .map(|_| {
                s.spawn(|| {
                    let mut meine = Vec::new();
                    loop {
                        let i = naechster.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some(x) = teile.get(i) else { return meine };
                        meine.push((i, f(x)));
                    }
                })
            })
            .collect();
        laeufer.into_iter().flat_map(|l| l.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
    });
    out.sort_by_key(|(i, _)| *i);
    out.into_iter().map(|(_, r)| r).collect()
}

/// Lädt den Ordner und den Git-Stand im Hintergrund, das Fenster bleibt dabei bedienbar.
pub fn laden_starten(root: PathBuf, tx: Sender<Msg>, wake: Wake) {
    std::thread::spawn(move || {
        let _ = tx.send(Msg::Loaded(load_folder(&root)));
        wake();
    });
}

pub fn git_starten(root: PathBuf, tx: Sender<Msg>, wake: Wake) {
    std::thread::spawn(move || {
        let _ = tx.send(Msg::Git(git_status(&root)));
        wake();
    });
}

/// Alle Textdateien unter `root`: (Pfad relativ mit '/', Inhalt mit '\n', hatte '\r\n').
pub fn load_folder(root: &Path) -> Vec<(String, String, bool)> {
    let mut out: Vec<_> = parallel(&scan(root), |(path, _)| read_text(path).map(|(text, crlf)| (rel_path(root, path), text, crlf))).into_iter().flatten().collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// Alle Dateien unter root (ohne .git/target/…) mit Änderungszeit.
fn scan(root: &Path) -> Vec<(PathBuf, std::time::SystemTime)> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for e in entries.flatten() {
            let path = e.path();
            let Ok(meta) = e.metadata() else { continue };
            if meta.is_dir() {
                if !SKIP_DIRS.contains(&e.file_name().to_string_lossy().as_ref()) {
                    stack.push(path);
                }
                continue;
            }
            if meta.len() > MAX_FILE || e.file_name().to_string_lossy().ends_with(TMP) || out.len() >= MAX_FILES {
                continue;
            }
            out.push((path, meta.modified().unwrap_or(std::time::UNIX_EPOCH)));
        }
    }
    out
}

/// Textdatei lesen: (Text mit \n, hatte \r\n). Bilder, Programme usw. sind kein gültiges UTF-8 und fliegen raus.
pub fn read_text(path: &Path) -> Option<(String, bool)> {
    let text = std::fs::read_to_string(path).ok()?;
    if text.contains('\0') {
        return None;
    }
    Some((text.replace("\r\n", "\n"), text.contains("\r\n")))
}

/// Beobachtet den Ordner jede Sekunde und meldet geänderte oder neue Dateien, bis `alive` false wird.
/// So sieht Syntax sofort, wenn z. B. eine KI Dateien bearbeitet.
pub fn watch(root: PathBuf, alive: Arc<std::sync::atomic::AtomicBool>, tx: Sender<Msg>, wake: Wake) {
    std::thread::spawn(move || {
        let mut seen: std::collections::HashMap<PathBuf, std::time::SystemTime> = scan(&root).into_iter().collect();
        while alive.load(std::sync::atomic::Ordering::Relaxed) {
            std::thread::sleep(std::time::Duration::from_secs(1));
            let mut changed = Vec::new();
            let jetzt = scan(&root);
            #[cfg(neu)]
            {
                let da: std::collections::HashSet<&PathBuf> = jetzt.iter().map(|(p, _)| p).collect();
                let weg: Vec<PathBuf> = seen.keys().filter(|p| !da.contains(p)).cloned().collect();
                if !weg.is_empty() {
                    seen.retain(|p, _| da.contains(p));
                    if tx.send(Msg::Gone(weg.iter().map(|p| rel_path(&root, p)).collect())).is_err() {
                        break;
                    }
                    wake();
                }
            }
            for (path, time) in jetzt {
                if seen.get(&path) != Some(&time) {
                    seen.insert(path.clone(), time);
                    if let Some((text, crlf)) = read_text(&path) {
                        changed.push((rel_path(&root, &path), text, crlf));
                    }
                }
            }
            if !changed.is_empty() {
                if tx.send(Msg::Changed(changed)).is_err() {
                    break;
                }
                wake();
            }
        }
    });
}

fn rel_path(root: &Path, path: &Path) -> String {
    path.strip_prefix(root).unwrap_or(path).to_string_lossy().replace('\\', "/")
}

/// Speichert absturzsicher: erst alles in eine Zwischendatei, dann in einem Schritt tauschen.
/// Geht etwas schief, ist die alte Datei noch ganz.
pub fn save(root: &Path, rel: &str, text: &str, crlf: bool) -> std::io::Result<()> {
    let path = root.join(rel);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let path = path.canonicalize().unwrap_or(path); // bei einer Verknüpfung das Ziel ersetzen, nicht die Verknüpfung
    if std::fs::metadata(&path).is_ok_and(|m| m.permissions().readonly()) {
        return Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, "schreibgeschützt"));
    }
    let text = if crlf { text.replace('\n', "\r\n") } else { text.to_owned() };
    let mut tmp = path.clone().into_os_string();
    tmp.push(TMP);
    let schreiben = || {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
        drop(f);
        // Virenscanner halten Dateien unter Windows manchmal kurz fest
        for _ in 0..5 {
            if std::fs::rename(&tmp, &path).is_ok() {
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(40));
        }
        std::fs::rename(&tmp, &path)
    };
    schreiben().inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// Legt eine leere Datei an; gibt es sie schon (auch als Bild oder zu groß zum Laden), kommt `AlreadyExists`.
pub fn anlegen(root: &Path, rel: &str) -> std::io::Result<()> {
    let path = root.join(rel);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::File::create_new(path).map(|_| ())
}

/// Benennt um, ohne eine andere Datei zu überschreiben. Nur groß/klein ändern geht: das ist dieselbe Datei.
pub fn umbenennen(root: &Path, alt: &str, neu: &str) -> std::io::Result<()> {
    let (alt, neu) = (root.join(alt), root.join(neu));
    if std::fs::symlink_metadata(&neu).is_ok() && alt.canonicalize()? != neu.canonicalize()? {
        return Err(std::io::ErrorKind::AlreadyExists.into());
    }
    std::fs::rename(alt, neu)
}

// ───────────────────────── Suche ─────────────────────────

/// Byte-Bereiche aller Treffer. Err, wenn der reguläre Ausdruck kaputt ist.
pub fn find_matches(text: &str, query: &str, case: bool, word: bool, regex: bool) -> Result<Vec<Range<usize>>, ()> {
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let mut pattern = if regex { query.to_owned() } else { regex::escape(query) };
    if word {
        pattern = format!(r"\b(?:{pattern})\b");
    }
    let re = regex::RegexBuilder::new(&pattern).case_insensitive(!case).build().map_err(|_| ())?;
    Ok(re.find_iter(text).filter(|m| !m.is_empty()).take(10_000).map(|m| m.range()).collect())
}

// ───────────────────────── Git ─────────────────────────

pub fn git(root: &Path, args: &[&str]) -> Result<String, String> {
    let out = command("git").args(args).current_dir(root).output().map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        Err(err.lines().find(|l| !l.trim().is_empty()).unwrap_or("git ist fehlgeschlagen").to_owned())
    }
}

/// (Pfad relativ zu `root`, Art 'M'/'U'/'D', bereitgestellt). None, wenn `root` kein Git-Repo ist.
pub fn git_status(root: &Path) -> Option<Vec<(String, char, bool)>> {
    let prefix = git(root, &["rev-parse", "--show-prefix"]).ok()?;
    let out = git(root, &["status", "--porcelain=v1", "-z", "--untracked-files=all"]).ok()?;
    Some(parse_porcelain(&out, prefix.trim()))
}

fn parse_porcelain(out: &str, prefix: &str) -> Vec<(String, char, bool)> {
    let mut res = Vec::new();
    let mut parts = out.split('\0');
    while let Some(e) = parts.next() {
        if e.len() < 4 {
            continue;
        }
        let (x, y) = (e.as_bytes()[0] as char, e.as_bytes()[1] as char);
        if matches!(x, 'R' | 'C') {
            parts.next(); // bei Umbenennungen folgt noch der alte Pfad
        }
        // git gibt Pfade ab Repo-Wurzel an, wir brauchen sie ab dem geöffneten Ordner
        let Some(path) = e[3..].strip_prefix(prefix) else { continue };
        let kind = if x == '?' || x == 'A' { 'U' } else if x == 'D' || y == 'D' { 'D' } else { 'M' };
        // Halb bereitgestellt ("MM") zählt als offen, sonst geht der Rest beim Commit verloren
        let staged = !matches!(x, ' ' | '?') && y == ' ';
        res.push((path.to_owned(), kind, staged));
    }
    res
}

// ───────────────────────── Shell ─────────────────────────

/// Startet `cmdline` in cmd.exe und schickt die Ausgabe. Gibt die Prozess-ID und den Eingang für Eingaben zurück.
pub fn spawn_shell(cmdline: &str, cwd: &Path, tx: Sender<Msg>, wake: Wake) -> std::io::Result<(u32, Option<std::process::ChildStdin>)> {
    let mut c = command("cmd");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // chcp 65001: Umlaute kommen als UTF-8 statt in der alten DOS-Codepage
        c.raw_arg(format!("/S /C \"chcp 65001 >nul & {cmdline}\""));
    }
    #[cfg(not(windows))]
    c.args(["-c", cmdline]);
    let mut child = c
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let (pid, eingang) = (child.id(), child.stdin.take());
    let readers: Vec<_> = [
        Box::new(child.stdout.take().unwrap()) as Box<dyn Read + Send>,
        Box::new(child.stderr.take().unwrap()),
    ]
    .into_iter()
    .enumerate()
    .map(|(q, mut pipe)| {
        let (tx, wake) = (tx.clone(), wake.clone());
        std::thread::spawn(move || {
            // Nicht auf ganze Zeilen warten: `input("Name: ")` fragt ohne Zeilenende
            let (mut buf, mut offen) = ([0; 8192], Vec::new());
            while let Ok(n @ 1..) = pipe.read(&mut buf) {
                offen.extend_from_slice(&buf[..n]);
                let text = text_stueck(&mut offen);
                if tx.send(Msg::Text(q, text)).is_err() {
                    break;
                }
                wake();
            }
        })
    })
    .collect();
    std::thread::spawn(move || {
        for r in readers {
            let _ = r.join();
        }
        let code = child.wait().ok().and_then(|s| s.code());
        let _ = tx.send(Msg::Done(code));
        wake();
    });
    Ok((pid, eingang))
}

/// Nimmt aus `offen`, was als Text fertig ist. Ein am Ende zerschnittenes Zeichen (Umlaut, Emoji) bleibt für das nächste Stück liegen.
fn text_stueck(offen: &mut Vec<u8>) -> String {
    let bis = match std::str::from_utf8(offen) {
        Err(e) if e.error_len().is_none() => e.valid_up_to(),
        // fertig, oder gar kein UTF-8: dann ersetzt from_utf8_lossy die kaputten Stellen
        _ => offen.len(),
    };
    String::from_utf8_lossy(&offen.drain(..bis).collect::<Vec<_>>()).into_owned()
}

/// Beendet einen Prozess samt allem, was er gestartet hat (z. B. cargo run -> dein Programm).
pub fn kill_tree(pid: u32) {
    let _ = command("taskkill").args(["/PID", &pid.to_string(), "/T", "/F"]).output();
}

// ───────────────────────── Cargo ─────────────────────────

/// `cargo check` im Hintergrund; schickt danach Probleme und lesbare Meldungen.
/// clippy = true: gründlicher, findet auch Stil- und Logikfehler (braucht `cargo clippy`).
pub fn cargo_check(root: PathBuf, clippy: bool, tx: Sender<Msg>, wake: Wake) {
    std::thread::spawn(move || {
        let tool = if clippy { "clippy" } else { "check" };
        // --all-targets: auch Tests, Beispiele und Benchmarks prüfen, sonst bleiben Fehler dort unsichtbar
        let out = command("cargo").args([tool, "--all-targets", "--message-format=json"]).current_dir(&root).output();
        let msg = match out {
            Ok(out) => {
                let (mut problems, mut text) = parse_check(&String::from_utf8_lossy(&out.stdout));
                pfade_ab_ordner(&root, &mut problems);
                // Eigene Stilregeln immer: Clippy meldet bei Compilerfehlern gar keine Warnungen
                problems.extend(own_style(&root));
                doppelte_weg(&mut problems);
                if text.is_empty() || !out.status.success() {
                    // Fehler ohne JSON, z. B. kaputte Cargo.toml, stehen nur in stderr
                    text.extend(String::from_utf8_lossy(&out.stderr).lines().map(str::to_owned));
                }
                // cargo gescheitert, aber kein Fehler mit Stelle im Code: sonst sähe es aus wie "Keine Probleme"
                if !out.status.success() && !problems.iter().any(|p| p.is_error) {
                    problems.push(nicht_geprueft(&text));
                }
                Msg::Check(problems, text)
            }
            Err(e) => {
                let text = vec![format!("cargo konnte nicht gestartet werden (ist Rust installiert?): {e}")];
                Msg::Check(vec![nicht_geprueft(&text)], text)
            }
        };
        let _ = tx.send(msg);
        wake();
    });
}

/// Pfad von Fehlern, bei denen cargo selbst nicht durchkam (rustc meldet dort nie etwas)
pub const CARGO_TOML: &str = "Cargo.toml";

/// Problem an der Cargo.toml: die erste Fehlerzeile von cargo, der Rest als Hinweis.
fn nicht_geprueft(text: &[String]) -> Problem {
    let i = text.iter().position(|l| l.starts_with("error")).unwrap_or(0);
    let zeile = text.get(i).map_or("cargo check ist fehlgeschlagen", |l| l.strip_prefix("error: ").unwrap_or(l));
    let rest: Vec<&str> = text.iter().skip(i + 1).map(|l| l.trim()).filter(|l| !l.is_empty()).take(6).collect();
    Problem {
        path: CARGO_TOML.to_owned(),
        line: 0,
        end: 0,
        cols: 0..1,
        msg: zeile.to_owned(),
        help: if rest.is_empty() { Vec::new() } else { vec![rest.join(" ")] },
        is_error: true,
        fixes: Vec::new(),
        code: None,
    }
}

/// In einem Workspace meldet rustc Pfade ab der Workspace-Wurzel, wir brauchen sie ab `root`.
/// Dateien außerhalb von `root` bekommen den ganzen Pfad und keine Korrekturen: dort hat keiner um Änderungen gebeten.
fn pfade_ab_ordner(root: &Path, problems: &mut [Problem]) {
    if problems.is_empty() {
        return;
    }
    let Ok(out) = command("cargo").args(["locate-project", "--workspace", "--message-format=plain"]).current_dir(root).output() else { return };
    let toml = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
    let (Some(ws), Ok(root)) = (toml.parent(), root.canonicalize()) else { return };
    if ws.canonicalize().map_or(true, |w| w == root) {
        return;
    }
    let neu = |p: &str| -> (String, bool) {
        let ganz = ws.join(p);
        match ganz.canonicalize().ok().and_then(|g| g.strip_prefix(&root).ok().map(Path::to_path_buf)) {
            Some(rel) => (rel.to_string_lossy().replace('\\', "/"), true),
            None => (ganz.to_string_lossy().replace('\\', "/"), false),
        }
    };
    for p in problems {
        p.path = neu(&p.path).0;
        p.fixes.retain_mut(|f| {
            f.edits.iter_mut().all(|e| {
                let (pfad, drin) = neu(&e.path);
                e.path = pfad;
                drin
            })
        });
    }
}

/// Eigene Stil-Regeln über alle .rs-Dateien, wenn Clippy nicht läuft.
/// Gleiche Meldung an gleicher Stelle nur einmal: --all-targets meldet Fehler fürs Programm und für die Tests,
/// und Clippy findet manches, was die eigenen Regeln auch finden (dann gewinnt der erste, Clippy hat oft den besseren Fix).
fn doppelte_weg(problems: &mut Vec<Problem>) {
    let mut schon = std::collections::HashSet::new();
    problems.retain(|p| schon.insert((p.path.clone(), p.line, p.cols.clone(), p.msg.clone())));
}

/// Alle .rs-Dateien des Projekts: (Pfad relativ mit '/', Inhalt)
pub(crate) fn rs_texte(root: &Path) -> Vec<(String, String)> {
    rs_lesen(&rs_liste(root))
}

/// Alle .rs-Dateien des Projekts: (Pfad relativ mit '/', voller Pfad, Änderungszeit)
pub(crate) fn rs_liste(root: &Path) -> Vec<(String, PathBuf, std::time::SystemTime)> {
    scan(root).into_iter().filter(|(path, _)| path.extension().is_some_and(|e| e == "rs")).map(|(path, zeit)| (rel_path(root, &path), path, zeit)).collect()
}

pub(crate) fn rs_lesen(liste: &[(String, PathBuf, std::time::SystemTime)]) -> Vec<(String, String)> {
    parallel(liste, |(rel, path, _)| Some((rel.clone(), read_text(path)?.0))).into_iter().flatten().collect()
}

fn own_style(root: &Path) -> Vec<Problem> {
    #[allow(unused_mut)]
    let mut lints = crate::analyse::Lints::aus_projekt(root);
    #[cfg(neu)]
    {
        lints.typen_pruefen = true;
    }
    let texte = rs_texte(root);
    #[allow(unused_mut)]
    let mut out: Vec<Problem> = parallel(&texte, |(rel, text)| crate::analyse::stil_mit(rel, text, &lints)).into_iter().flatten().collect();
    #[cfg(neu)]
    crate::neu::projekt(&mut out, &texte);
    out
}

fn parse_check(stdout: &str) -> (Vec<Problem>, Vec<String>) {
    let (mut problems, mut text) = (Vec::new(), Vec::new());
    for line in stdout.lines() {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else { continue };
        if v["reason"] != "compiler-message" {
            continue;
        }
        let m = &v["message"];
        let level = m["level"].as_str().unwrap_or("");
        if level != "error" && level != "warning" {
            continue;
        }
        if let Some(r) = m["rendered"].as_str() {
            text.extend(r.lines().map(str::to_owned));
        }
        let spans = m["spans"].as_array().map(Vec::as_slice).unwrap_or_default();
        let Some(mut span) = spans.iter().find(|s| s["is_primary"] == true) else { continue };
        // Steht der Fehler in einem Makro der Standardbibliothek (`println!` …), zur Aufrufstelle im eigenen Code gehen
        while std::path::Path::new(span["file_name"].as_str().unwrap_or("")).is_absolute() && span["expansion"]["span"].is_object() {
            span = &span["expansion"]["span"];
        }
        let num = |k: &str| span[k].as_u64().unwrap_or(1).saturating_sub(1) as usize;
        let (a, mut b) = (num("column_start"), num("column_end"));
        if span["line_end"] != span["line_start"] {
            b = usize::MAX; // geht über mehrere Zeilen: Rest der Zeile markieren
        }
        // "expected `i32`, found `&str`" steht nur am Span, sagt aber, welche Typen nicht passen
        let label = span["label"].as_str().filter(|l| l.starts_with("expected ")).map(str::to_owned);
        problems.push(Problem {
            path: span["file_name"].as_str().unwrap_or("").replace('\\', "/"),
            line: num("line_start"),
            end: num("line_end").max(num("line_start")),
            cols: a..b.max(a + 1),
            msg: m["message"].as_str().unwrap_or("").to_owned(),
            help: {
                #[allow(unused_mut)]
                let mut h: Vec<String> = label.into_iter().chain(hints(m)).collect();
                #[cfg(neu)]
                h.extend(crate::neu::hilfe(m["message"].as_str().unwrap_or("")));
                h
            },
            is_error: level == "error",
            fixes: {
                #[allow(unused_mut)]
                let mut f = fixes(m);
                #[cfg(neu)]
                f.extend(crate::neu::fixes(span));
                f
            },
            code: m["code"]["code"].as_str().filter(|c| c.starts_with('E')).map(str::to_owned),
        });
    }
    (problems, text)
}

/// help-/note-Kinder einer Meldung, mit Ersatztext wenn rustc einen vorschlägt.
fn hints(m: &serde_json::Value) -> Vec<String> {
    let kids = m["children"].as_array().map(Vec::as_slice).unwrap_or_default();
    kids.iter()
        .filter(|c| c["level"] == "help" || c["level"] == "note")
        // "`#[warn(x)]` on by default", Doku-Links und "function defined here" helfen beim Beheben nicht
        .filter(|c| c["message"].as_str().is_some_and(|t| !t.contains("on by default") && !t.contains("further information") && !t.ends_with("defined here")))
        .map(|c| {
            let mut h = c["message"].as_str().unwrap_or("").to_owned();
            let fix = c["spans"].as_array().into_iter().flatten().find_map(|s| s["suggested_replacement"].as_str());
            if let Some(fix) = fix.filter(|f| !f.is_empty()) {
                h = format!("{h}: `{}`", fix.trim());
            }
            h
        })
        .collect()
}

/// Korrekturen aus den help-Kindern: jede Stelle mit `suggested_replacement` (leer = löschen).
fn fixes(m: &serde_json::Value) -> Vec<Fix> {
    let kids = m["children"].as_array().map(Vec::as_slice).unwrap_or_default();
    kids.iter()
        .filter_map(|c| {
            let spans: Vec<&serde_json::Value> = c["spans"].as_array()?.iter().filter(|s| s["suggested_replacement"].is_string()).collect();
            let num = |s: &serde_json::Value, k: &str| s[k].as_u64().unwrap_or(1).saturating_sub(1) as usize;
            let edits: Vec<Edit> = spans
                .iter()
                .map(|s| Edit {
                    path: s["file_name"].as_str().unwrap_or("").replace('\\', "/"),
                    line: num(s, "line_start"),
                    col: num(s, "column_start"),
                    end_line: num(s, "line_end"),
                    end_col: num(s, "column_end"),
                    text: s["suggested_replacement"].as_str().unwrap_or("").to_owned(),
                })
                .collect();
            let sure = spans.iter().all(|s| s["suggestion_applicability"] == "MachineApplicable");
            (!edits.is_empty()).then(|| Fix { label: c["message"].as_str().unwrap_or("").to_owned(), sure, edits })
        })
        .collect()
}

/// Ist `cargo clippy` installiert?
pub fn has_clippy() -> bool {
    command("cargo").args(["clippy", "--version"]).output().is_ok_and(|o| o.status.success())
}

#[cfg(test)]
mod tests {
    #[test]
    fn formatieren_wie_cargo_fmt() {
        let dir = std::env::temp_dir().join("syntax_test_fmt");
        std::fs::create_dir_all(dir.join("a/src")).unwrap();
        std::fs::write(dir.join("Cargo.toml"), "[workspace]\n[workspace.package]\nedition = \"2024\"\n").unwrap();
        std::fs::write(dir.join("a/Cargo.toml"), "[package]\nedition.workspace = true\n").unwrap();
        let pfad = dir.join("a/src/main.rs");
        assert_eq!(edition(&pfad), "2024");
        std::fs::write(dir.join("a/Cargo.toml"), "[package]\nedition = \"2021\" # x\n").unwrap();
        assert_eq!(edition(&pfad), "2021");
        assert_eq!(formatieren(&pfad, "async  fn a( ){b();}").unwrap().as_deref(), Some("async fn a() {\n    b();\n}\n"));
        assert_eq!(formatieren(&pfad, "fn a( {").unwrap(), None, "kaputter Code bleibt");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn doppelte_meldungen_einmal() {
        let p = |line: usize, msg: &str| Problem { path: "src/main.rs".into(), line, end: line, cols: 4..9, msg: msg.into(), help: Vec::new(), is_error: true, fixes: Vec::new(), code: None };
        let mut v = vec![p(4, "cannot find value"), p(4, "cannot find value"), p(5, "cannot find value"), p(4, "andere Meldung")];
        doppelte_weg(&mut v);
        assert_eq!(v.len(), 3);
    }

    use super::*;

    #[test]
    fn korrekturen_anwenden() {
        let e = |line, col, end_col, text: &str| Edit { path: "a.rs".into(), line, col, end_line: line, end_col, text: text.into() };
        let text = "fn Rechnen() {}\nfn main() { let mut ä = Rechnen(); }";
        let (a, b, c) = (e(0, 3, 10, "rechnen"), e(1, 16, 20, ""), e(1, 24, 31, "rechnen"));
        assert_eq!(apply_edits(text, &[&c, &a, &b]), "fn rechnen() {}\nfn main() { let ä = rechnen(); }");
        // Alternativen an derselben Stelle: nur die erste zählt
        let (x, y) = (e(0, 3, 10, "eins"), e(0, 3, 10, "zwei"));
        assert_eq!(apply_edits(text, &[&x, &y]).lines().next(), Some("fn eins() {}"));
    }

    #[test]
    fn suche() {
        let t = "let x = Vec::new();\nlet vec = vec![1];";
        assert_eq!(find_matches(t, "vec", false, false, false).unwrap().len(), 3);
        assert_eq!(find_matches(t, "vec", true, false, false).unwrap().len(), 2);
        assert_eq!(find_matches(t, "vec", true, true, false).unwrap(), vec![24..27, 30..33]); // "vec!" zählt mit
        assert!(find_matches("vector", "vec", false, true, false).unwrap().is_empty());
        assert_eq!(find_matches(t, "let \\w+", false, false, true).unwrap().len(), 2);
        assert_eq!(find_matches(t, "a.b", false, false, false).unwrap().len(), 0); // Punkt ist hier kein Joker
        assert!(find_matches(t, "(", false, false, true).is_err());
        assert!(find_matches(t, "", false, false, false).unwrap().is_empty());
    }

    #[test]
    fn git_status_lesen() {
        let out = "M  app/src/a.rs\0 M app/b.rs\0MM app/c.rs\0?? app/neu.rs\0R  app/x.rs\0app/alt.rs\0 M anderes/d.rs\0";
        let r = parse_porcelain(out, "app/");
        assert_eq!(
            r,
            vec![
                ("src/a.rs".into(), 'M', true),
                ("b.rs".into(), 'M', false),
                ("c.rs".into(), 'M', false),
                ("neu.rs".into(), 'U', false),
                ("x.rs".into(), 'M', true),
            ]
        );
    }

    #[test]
    fn nichts_ueberschreiben() {
        let dir = std::env::temp_dir().join(format!("syntax-datei-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let schon_da = |r: std::io::Result<()>| r.unwrap_err().kind() == std::io::ErrorKind::AlreadyExists;
        std::fs::write(dir.join("logo.png"), [0, 159, 146]).unwrap();
        assert!(schon_da(anlegen(&dir, "logo.png")));
        anlegen(&dir, "neu/a.rs").unwrap();
        assert!(schon_da(umbenennen(&dir, "neu/a.rs", "logo.png")));
        assert_eq!(std::fs::read(dir.join("logo.png")).unwrap(), [0, 159, 146], "Bild unberührt");
        umbenennen(&dir, "neu/a.rs", "neu/A.rs").unwrap();
        umbenennen(&dir, "neu/A.rs", "b.rs").unwrap();

        save(&dir, "b.rs", "eins\nzwei\n", true).unwrap();
        save(&dir, "b.rs", "drei\n", true).unwrap();
        assert_eq!(std::fs::read(dir.join("b.rs")).unwrap(), b"drei\r\n");
        // Tauschen geht nicht (Ziel ist ein Ordner): Fehler, und keine Zwischendatei bleibt liegen
        assert!(save(&dir, "neu", "x", false).is_err());
        assert!(!dir.join(format!("b.rs{TMP}")).exists() && !dir.join(format!("neu{TMP}")).exists());
        // Rest von einem Absturz taucht nicht im Dateibaum auf
        std::fs::write(dir.join(format!("b.rs{TMP}")), "halb").unwrap();
        assert_eq!(load_folder(&dir).iter().map(|f| f.0.as_str()).collect::<Vec<_>>(), ["b.rs"]);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn cargo_gescheitert_ist_ein_fehler() {
        let t = |z: &[&str]| nicht_geprueft(&z.iter().map(|l| l.to_string()).collect::<Vec<_>>());
        let p = t(&["warning: x", "error: failed to get `a`", "", "Caused by:", "  weg"]);
        assert!(p.is_error && p.path == CARGO_TOML);
        assert_eq!((p.msg.as_str(), p.help), ("failed to get `a`", vec!["Caused by: weg".to_owned()]));
        assert_eq!(t(&["cargo fehlt"]).msg, "cargo fehlt");
        assert!(!t(&[]).msg.is_empty());
    }

    #[test]
    fn workspace_pfade_ab_dem_mitglied() {
        let ws = std::env::temp_dir().join(format!("syntax-ws-{}", std::process::id()));
        for m in ["a", "b"] {
            save(&ws, &format!("{m}/Cargo.toml"), &format!("[package]\nname = \"{m}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n"), false).unwrap();
            save(&ws, &format!("{m}/src/lib.rs"), "", false).unwrap();
        }
        save(&ws, "Cargo.toml", "[workspace]\nmembers = [\"a\", \"b\"]\n", false).unwrap();
        let problem = |pfad: &str| {
            let edit = Edit { path: pfad.into(), line: 0, col: 0, end_line: 0, end_col: 0, text: String::new() };
            Problem { path: pfad.into(), fixes: vec![Fix { label: String::new(), sure: true, edits: vec![edit] }], ..nicht_geprueft(&[]) }
        };
        let mut ps = vec![problem("a/src/lib.rs"), problem("b/src/lib.rs")];
        pfade_ab_ordner(&ws.join("a"), &mut ps);
        assert_eq!((ps[0].path.as_str(), ps[0].fixes[0].edits[0].path.as_str()), ("src/lib.rs", "src/lib.rs"));
        assert!(ps[1].path.ends_with("b/src/lib.rs") && Path::new(&ps[1].path).is_absolute() && ps[1].fixes.is_empty());
        // an der Wurzel bleibt alles, wie rustc es meldet
        let mut ps = vec![problem("a/src/lib.rs")];
        pfade_ab_ordner(&ws, &mut ps);
        assert_eq!((ps[0].path.as_str(), ps[0].fixes.len()), ("a/src/lib.rs", 1));
        std::fs::remove_dir_all(&ws).ok();
    }

    #[test]
    fn cargo_meldungen_lesen() {
        let out = r#"{"reason":"compiler-artifact"}
{"reason":"compiler-message","message":{"level":"warning","message":"unused variable: `x`","rendered":"warning: unused\n --> src\\main.rs:3:9","spans":[{"is_primary":true,"file_name":"src\\main.rs","line_start":3,"line_end":3,"column_start":9,"column_end":10}],"children":[{"level":"help","message":"if this is intentional, prefix it with an underscore","spans":[{"suggested_replacement":"_x"}]}]}}
{"reason":"compiler-message","message":{"level":"error","message":"kaputt","rendered":"error: kaputt","spans":[]}}"#;
        let (p, text) = parse_check(out);
        assert_eq!(p.len(), 1);
        assert_eq!((p[0].path.as_str(), p[0].line, p[0].is_error), ("src/main.rs", 2, false));
        assert_eq!(text.len(), 3);
        assert_eq!(p[0].cols, 8..9);
        assert_eq!(p[0].help, ["if this is intentional, prefix it with an underscore: `_x`"]);
    }
}
