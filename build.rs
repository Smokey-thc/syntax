// - src/neu.rs da: die neuen Sachen werden mitgebaut (`cfg(neu)`), Datei löschen = alles Neue weg
// - Windows: Logo als Icon in die .exe (Explorer, Taskleiste, Verknüpfungen)
fn main() {
    println!("cargo::rustc-check-cfg=cfg(neu)");
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=assets/syntax.res");
    if std::path::Path::new("src/neu.rs").exists() {
        println!("cargo:rustc-cfg=neu");
    }
    let res = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("assets/syntax.res");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") && res.exists() {
        println!("cargo:rustc-link-arg-bins={}", res.display());
    }
}
