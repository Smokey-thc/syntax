//! Updates: fragt syntax-editor.app nach der neuesten Version, lädt den Installer und prüft ihn.
//! Geladen wird mit dem curl von Windows (ab Windows 10 dabei), so braucht Syntax keine eigene Netzwerk-Bibliothek.
//! Übertragen wird dabei nichts über den Nutzer oder sein Projekt.
use crate::backend::{command, Wake};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const SEITE: &str = "https://syntax-editor.app";

#[derive(Clone, Debug, PartialEq)]
pub struct Neu {
    pub version: String,
    sha256: String,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub enum Stand {
    #[default]
    Nichts,
    Sucht,
    Aktuell,
    Da(Neu),
    Laedt(Neu),
    Bereit(Neu, PathBuf),
    /// Meldung und, falls nur das Laden schiefging, das Update für den nächsten Versuch
    Fehler(String, Option<Neu>),
}

/// Stand der Suche; Hintergrund-Threads schreiben hinein, die Oberfläche liest.
#[derive(Clone, Default)]
pub struct Update(Arc<Mutex<Stand>>);

impl Update {
    pub fn stand(&self) -> Stand {
        self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone()
    }

    pub fn setze(&self, s: Stand) {
        *self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = s;
    }

    /// Sucht im Hintergrund. `leise`: beim Start, ohne Internet kommt dann keine Fehlermeldung.
    pub fn suchen(&self, leise: bool, wake: Wake) {
        self.setze(Stand::Sucht);
        let ich = self.clone();
        std::thread::spawn(move || {
            ich.setze(match suche(&seite()) {
                Ok(Some(neu)) => Stand::Da(neu),
                Ok(None) if !leise => Stand::Aktuell,
                Err(e) if !leise => Stand::Fehler(e, None),
                _ => Stand::Nichts,
            });
            wake();
        });
    }

    pub fn laden(&self, neu: Neu, wake: Wake) {
        self.setze(Stand::Laedt(neu.clone()));
        let ich = self.clone();
        std::thread::spawn(move || {
            let ziel = std::env::temp_dir().join(format!("Syntax-Setup-{}.exe", neu.version));
            ich.setze(match lade(&seite(), &neu, &ziel) {
                Ok(()) => Stand::Bereit(neu, ziel),
                Err(e) => Stand::Fehler(e, Some(neu)),
            });
            wake();
        });
    }
}

/// Startet den Installer; er ersetzt Syntax und öffnet es danach wieder mit demselben Ordner.
pub fn installieren(setup: &Path, ordner: Option<&Path>) -> std::io::Result<()> {
    let mut c = command(&setup.to_string_lossy());
    c.args(["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/NEUSTART=1"]);
    if let Some(o) = ordner {
        c.arg(format!("/ORDNER={}", o.display()));
    }
    c.spawn().map(|_| ())
}

/// Nur Entwickler-Builds dürfen zum Testen woanders suchen.
pub fn seite() -> String {
    std::env::var("SYNTAX_UPDATE_SEITE").ok().filter(|_| cfg!(debug_assertions)).unwrap_or_else(|| SEITE.to_owned())
}

fn windows(prog: &str) -> String {
    // voller Pfad: sonst könnte ein anderes curl.exe aus PATH oder dem Projektordner starten
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_owned());
    format!("{root}\\System32\\{prog}")
}

pub fn curl(args: &[&str]) -> Result<String, String> {
    let nur = if cfg!(debug_assertions) { "=https,http,file" } else { "=https" };
    let out = command(&windows("curl.exe"))
        .args(["-q", "-fsSL", "--proto", nur, "--proto-redir", nur, "--connect-timeout", "10"])
        .args(args)
        .output()
        .map_err(|e| format!("curl: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_owned())
    }
}

fn suche(seite: &str) -> Result<Option<Neu>, String> {
    let text = curl(&["--max-time", "20", "--max-filesize", "65536", &format!("{seite}/version.json")])?;
    let v: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| format!("version.json: {e}"))?;
    let (Some(version), Some(sha)) = (v["version"].as_str(), v["sha256"].as_str()) else { return Err("version.json ist unvollständig".into()) };
    if !ist_neuer(version, env!("CARGO_PKG_VERSION")) {
        return Ok(None);
    }
    Ok(Some(Neu { version: version.to_owned(), sha256: sha.to_ascii_lowercase() }))
}

fn zahlen(v: &str) -> Option<Vec<u32>> {
    let z: Vec<u32> = v.split('.').map(|t| t.parse().ok()).collect::<Option<_>>()?;
    (z.len() == 3).then_some(z)
}

/// Nur echte `1.2.3`-Versionen zählen; die Version landet auch in Dateiname und Adresse.
fn ist_neuer(neu: &str, alt: &str) -> bool {
    matches!((zahlen(neu), zahlen(alt)), (Some(n), Some(a)) if n > a)
}

fn lade(seite: &str, neu: &Neu, ziel: &Path) -> Result<(), String> {
    // Version in der Adresse, sonst liefert der Zwischenspeicher von Cloudflare noch den alten Installer
    let url = format!("{seite}/Syntax-Setup.exe?v={}", neu.version);
    curl(&["--max-time", "900", "-o", &ziel.to_string_lossy(), &url])?;
    if sha256(ziel)? == neu.sha256 {
        return Ok(());
    }
    let _ = std::fs::remove_file(ziel);
    Err("die Prüfsumme passt nicht, das Update wurde nicht installiert".into())
}

pub fn sha256(datei: &Path) -> Result<String, String> {
    let out = command(&windows("certutil.exe")).arg("-hashfile").arg(datei).arg("SHA256").output().map_err(|e| format!("certutil: {e}"))?;
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| l.split_whitespace().collect::<String>().to_ascii_lowercase())
        .find(|l| l.len() == 64 && l.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or_else(|| "die Prüfsumme ließ sich nicht berechnen".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versionen_vergleichen() {
        assert!(ist_neuer("0.2.0", "0.1.9") && ist_neuer("0.10.0", "0.9.9") && ist_neuer("1.0.0", "0.99.99"));
        assert!(!ist_neuer("0.1.0", "0.1.0") && !ist_neuer("0.1.0", "0.2.0"));
        for kaputt in ["", "1", "1.0", "1.0.0.0", "1.0.x", "9.0.0&x", "../9.0.0"] {
            assert!(!ist_neuer(kaputt, "0.1.0"), "{kaputt}");
        }
    }

    #[test]
    #[cfg(windows)]
    fn suchen_laden_pruefen() {
        let dir = std::env::temp_dir().join(format!("syntax-update-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let seite = format!("file:///{}", dir.to_string_lossy().replace('\\', "/"));
        assert!(suche(&seite).is_err(), "keine version.json");
        // SHA-256 von "abc"
        let sha = "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD";
        std::fs::write(dir.join("version.json"), format!(r#"{{"version":"99.0.0","sha256":"{sha}"}}"#)).unwrap();
        let neu = suche(&seite).unwrap().unwrap();
        let (quelle, ziel) = (dir.join("Syntax-Setup.exe"), dir.join("geladen.exe"));
        std::fs::write(&quelle, "abc").unwrap();
        lade(&seite, &neu, &ziel).unwrap();
        assert_eq!(std::fs::read(&ziel).unwrap(), b"abc");
        std::fs::write(&quelle, "abd").unwrap();
        assert!(lade(&seite, &neu, &ziel).is_err() && !ziel.exists(), "falsche Prüfsumme: Datei ist weg");
        std::fs::write(dir.join("version.json"), format!(r#"{{"version":"{}","sha256":"{sha}"}}"#, env!("CARGO_PKG_VERSION"))).unwrap();
        assert_eq!(suche(&seite), Ok(None));
        std::fs::remove_dir_all(&dir).ok();
    }
}
