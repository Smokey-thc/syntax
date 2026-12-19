// - src/neu.rs da: die neuen Sachen werden mitgebaut (`cfg(neu)`), Datei löschen = alles Neue weg
// - Windows: Logo als Icon in die .exe (Explorer, Taskleiste, Verknüpfungen)
// - Rust-Wissen-Vault da: die Datenbank kommt mit in die .exe (zum Weitergeben); sonst bleibt sie leer
fn main() {
    println!("cargo::rustc-check-cfg=cfg(neu)");
    println!("cargo::rustc-check-cfg=cfg(mcp)");
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=assets/syntax.res");
    if std::path::Path::new("src/neu.rs").exists() {
        println!("cargo:rustc-cfg=neu");
    }
    // src/mcp.rs da: syntax-check kann `--mcp` (Server für Claude Code, Codex …)
    if std::path::Path::new("src/mcp.rs").exists() {
        println!("cargo:rustc-cfg=mcp");
    }
    let res = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("assets/syntax.res");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") && res.exists() {
        println!("cargo:rustc-link-arg-bins={}", res.display());
    }
    datenbank_einpacken();
}

/// Schreibt methoden.json, syntax.json und fehler.json (Code → [kurz, Erklärung]) nach OUT_DIR.
fn datenbank_einpacken() {
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let home = std::env::var_os("USERPROFILE").map_or_else(|| ".".into(), std::path::PathBuf::from);
    let daten = home.join("Documents").join("Rust Wissen Vault").join("_daten");
    let lies = |name: &str| {
        let pfad = daten.join(name);
        println!("cargo:rerun-if-changed={}", pfad.display());
        std::fs::read_to_string(pfad).ok()
    };
    let methoden = lies("methoden.json");
    let syntax = lies("syntax.json");
    // Fehlercodes wie analyse::fehlercodes: die Erklärung steht in der Notiz unter "## Erklärung"
    let mut fehler = serde_json::Map::new();
    if let Some(index) = lies("index.json").and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()) {
        let vault = daten.parent().unwrap_or(&daten);
        for (pfad, n) in index["notizen"].as_object().into_iter().flatten() {
            let (Some("fehlercode"), Some(code), Some(kurz)) = (n["art"].as_str(), n["pfad"].as_str(), n["kurz"].as_str()) else { continue };
            let text = std::fs::read_to_string(vault.join(pfad)).unwrap_or_default();
            let erkl = text.split_once("## Erklärung").map_or("", |(_, r)| r.split("\n## ").next().unwrap_or("")).trim();
            fehler.insert(code.to_owned(), serde_json::json!([kurz.trim(), if erkl.is_empty() { kurz.trim() } else { erkl }]));
        }
    }
    let ok = methoden.is_some() && syntax.is_some();
    std::fs::write(out.join("methoden.json"), if ok { methoden.unwrap() } else { String::new() }).unwrap();
    std::fs::write(out.join("syntax.json"), syntax.unwrap_or_default()).unwrap();
    std::fs::write(out.join("fehler.json"), serde_json::Value::Object(fehler).to_string()).unwrap();
}
