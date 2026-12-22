//! `syntax-check --mcp`: dieselbe Prüfung als MCP-Server (stdio, JSON-RPC pro Zeile) für Claude Code, Codex & Co.
//! Jedes Werkzeug startet die eigene .exe mit den normalen Argumenten, so gibt es nur eine Logik.
use serde_json::{json, Value};
use std::io::{BufRead, Write};

pub fn server() {
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for zeile in stdin.lock().lines() {
        let Ok(zeile) = zeile else { break };
        if zeile.trim().is_empty() {
            continue;
        }
        if let Some(antwort) = antwort(&zeile) {
            // stdout gehört nur dem Protokoll: eine Nachricht pro Zeile
            let _ = writeln!(stdout, "{antwort}");
            let _ = stdout.flush();
        }
    }
}

/// Antwort auf eine Nachricht; Benachrichtigungen (ohne id) bekommen keine.
fn antwort(zeile: &str) -> Option<Value> {
    let Ok(msg) = serde_json::from_str::<Value>(zeile) else {
        return Some(json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": "parse error"}}));
    };
    let id = msg.get("id")?.clone();
    let p = &msg["params"];
    let ergebnis = match msg["method"].as_str().unwrap_or("") {
        "initialize" => json!({
            "protocolVersion": p["protocolVersion"].as_str().unwrap_or("2025-06-18"),
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "syntax", "version": env!("CARGO_PKG_VERSION")},
        }),
        "ping" => json!({}),
        "tools/list" => json!({"tools": werkzeuge()}),
        "tools/call" => aufruf(p["name"].as_str().unwrap_or(""), &p["arguments"]),
        m => return Some(json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": format!("unknown method: {m}")}})),
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": ergebnis}))
}

fn werkzeuge() -> Value {
    json!([
        {
            "name": "rust_check",
            "description": "Check a Rust project (folder with Cargo.toml): compiler errors, warnings and style rules, one short line per problem with file:line:column, message, fix and the affected code line. No need to read the files first. fix=true applies only fixes that are 100% safe and undoes any that would add errors.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "folder": {"type": "string", "description": "Absolute path of the project folder (contains Cargo.toml)"},
                    "fix": {"type": "boolean", "description": "Apply safe fixes, then report what is left"},
                    "english": {"type": "boolean", "description": "Original English compiler messages instead of German"}
                },
                "required": ["folder"]
            }
        },
        {
            "name": "rust_explain",
            "description": "Explain in German (or English with english=true) what Rust code does at a line or line range, using a built-in Rust knowledge base (methods matched to the certain type). Use it instead of reading docs.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "file": {"type": "string", "description": "Absolute path of the .rs file"},
                    "lines": {"type": ["string", "integer"], "description": "A line like \"12\" or a range like \"10-20\""},
                    "english": {"type": "boolean", "description": "Explain in English instead of German"}
                },
                "required": ["file", "lines"]
            }
        }
    ])
}

fn aufruf(name: &str, a: &Value) -> Value {
    // KIs schicken die Zeile gern als Zahl statt als Text
    let text = |a: &Value, k: &str| a[k].as_str().map(str::to_owned).or_else(|| a[k].as_u64().map(|n| n.to_string())).unwrap_or_default();
    // Pfad darf nicht leer sein oder wie ein Schalter aussehen, sonst würde er als Option gelesen
    let pfad = text(a, if name == "rust_explain" { "file" } else { "folder" });
    if pfad.is_empty() || pfad.starts_with('-') {
        return fehler("folder/file missing or invalid".into());
    }
    let mut args: Vec<String> = match name {
        "rust_check" => vec![text(a, "folder")],
        "rust_explain" => vec!["--erklaer".into(), format!("{}:{}", text(a, "file"), text(a, "lines"))],
        _ => return fehler(format!("unknown tool: {name}")),
    };
    for (k, flag) in [("fix", "--fix"), ("english", "--en")] {
        if a[k].as_bool() == Some(true) && (k != "fix" || name == "rust_check") {
            args.push(flag.into());
        }
    }
    let exe = match std::env::current_exe() {
        Ok(e) => e,
        Err(e) => return fehler(e.to_string()),
    };
    match crate::backend::command(&exe.to_string_lossy()).args(&args).output() {
        // Exit 0/1 = Ergebnis (1 heißt nur: Fehler im geprüften Code), 2 = Prüfen ging nicht
        Ok(o) => {
            let mut s = String::from_utf8_lossy(&o.stdout).into_owned();
            if s.trim().is_empty() {
                s = if o.status.success() { "Keine Probleme gefunden.".into() } else { String::from_utf8_lossy(&o.stderr).into_owned() };
            }
            json!({"content": [{"type": "text", "text": s}], "isError": o.status.code() == Some(2)})
        }
        Err(e) => fehler(e.to_string()),
    }
}

fn fehler(text: String) -> Value {
    json!({"content": [{"type": "text", "text": text}], "isError": true})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protokoll() {
        let init = antwort(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}"#).unwrap();
        assert_eq!(init["result"]["protocolVersion"], "2025-03-26");
        assert!(antwort(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).is_none(), "Benachrichtigung: keine Antwort");
        let liste = antwort(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#).unwrap();
        assert_eq!(liste["result"]["tools"].as_array().unwrap().len(), 2);
        assert_eq!(antwort(r#"{"jsonrpc":"2.0","id":3,"method":"gibts/nicht"}"#).unwrap()["error"]["code"], -32601);
        assert_eq!(antwort("kaputt").unwrap()["error"]["code"], -32700);
        // fehlender Ordner oder einer, der wie ein Schalter aussieht: Fehler statt Aufruf
        assert_eq!(aufruf("rust_check", &json!({}))["isError"], true);
        assert_eq!(aufruf("rust_check", &json!({"folder": "--fix"}))["isError"], true);
        assert_eq!(aufruf("gibts_nicht", &json!({}))["isError"], true);
    }
}
