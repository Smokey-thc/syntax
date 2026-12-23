<p align="center">
  <img src="website/favicon.svg" width="96" alt="Syntax logo">
</p>

<h1 align="center">Syntax</h1>

<p align="center">
  <b>The code editor that finds your mistakes and explains your code. No AI involved.</b><br>
  Made for Rust. Python, JavaScript, HTML and more come as language plugins you download when you need them.
</p>

<p align="center">
  <a href="https://syntax-editor.app">syntax-editor.app</a> · <a href="README.de.md">Deutsch</a>
</p>

---

## What is Syntax?

Syntax is a simple, fast editor for Rust, built with [egui](https://github.com/emilk/egui). It checks your code every time you save and shows each problem right where it happens: the line turns red, and next to it you see what is wrong and how to fix it.

The built-in analyzer also explains what a line or a whole block does. It does not use AI for that, but a knowledge base of more than 2800 functions and methods from the Rust standard library. That is why it always gives the same, traceable answer.

> The interface, the explanations and `syntax-check` work in English and German. In English you see Rust's original error messages; the extra notes on error codes (like `E0382`) are German only.

## Features

**Find and fix problems**
- Errors and warnings right in the line, highlighted red or yellow, with a suggested fix
- 🔧 **Fix** with one click: Syntax applies Rust's own correction, renames apply to the whole project
- **Fix all** fixes every safe problem at once
- Problems spanning several lines are marked completely
- Notices right away when files change on disk (for example by an AI), reloads them and checks again; files deleted outside the editor disappear from the file tree and tabs

**Understand your code**
- Grey hints after the current line. They never end up in your file.
- Hover a method to see what it does, matched to the exact type in your code (`HashMap::insert` instead of `Vec::insert`), also when the type is defined in another file. If the type is not certain, Syntax says so instead of guessing
- A one-sentence summary for a block: "This block reads files, prints something …"
- Autocomplete: `.pu` → `.push()` with an explanation. If the type is certain, you only see what exists on it, including your own methods and fields. Pick with the keyboard or the mouse
- Compiler errors with a code (like `E0382`) come with an explanation in German, in the editor and in `syntax-check`

**Editor**
- New files become `.rs` automatically and are named right in the file tree
- Brackets and quotes close themselves: `()`, `[]`, `{}`, `""`
- F2 renames a variable, function, type, field or method in every file. If it is not certain that a place means the same name, Syntax explains why and changes nothing; if the next check finds new errors, it undoes the rename
- `cargo check` or Clippy on save, F5 runs the program, F6 runs the tests (`cargo test`)
- Format on save like `cargo fmt`, with your `rustfmt.toml` (turn it on under **Settings › Analysis**)
- Git: view changes, stage, commit, push and pull
- 21 color themes, your own code and UI font, every shortcut can be changed
- Interface in English or German

## For AI assistants: `syntax-check`

Any AI model that can run commands can use Syntax with a single command. The AI no longer has to search for problems: Syntax finds them, gives the fix and shows the affected line. The AI only does the repair. That saves a lot of tokens.

```text
> syntax-check --en
src/main.rs:10:21 error: mismatched types | fix: expected `i32`, found `&str`
    let zahl: i32 = "5";
src/main.rs:7:9 warning: the loop variable `i` is only used to index `v` | fix: consider using an iterator: `for <item> in &v`
    for i in 0..v.len() {
1 error, 1 warning.
```

For the same kind of code the raw compiler output is several times longer; `syntax-check` prints only what is needed.

```text
syntax-check [folder] [--fix] [--en] [--clippy]

--fix      apply safe fixes itself, then show only what is left
--en       everything in English (default: German)
--clippy   also run Clippy (must be installed)
```

Exit code: `0` no errors, `1` errors found, `2` checking failed.

**Let it explain code** instead of having the AI read documentation:

```text
syntax-check --explain src/main.rs:4 --en
```

With `file:from-to` you also get one sentence about what the whole block does.

**How to teach your AI**, for example in `AGENTS.md`:

```text
Check Rust code with `syntax-check --en`. Don't search for errors yourself and
don't read files to find them. Fix only the reported lines and run
syntax-check again until "No problems." appears.
```

**As an MCP server** for Claude Code, Codex and other MCP clients: `syntax-check --mcp` offers the tools `rust_check` (check a project, optionally with safe fixes) and `rust_explain` (explain lines).

```text
claude mcp add syntax -s user -- C:\path\to\syntax-check.exe --mcp
```

Codex, in `~/.codex/config.toml`:

```toml
[mcp_servers.syntax]
command = "C:\\path\\to\\syntax-check.exe"
args = ["--mcp"]
```

## Build it yourself

All you need is [Rust](https://rustup.rs). Clippy is not required: Syntax checks **480 style rules for 272 lints** from Clippy and Rust on its own, across multiple lines too, most of them with a one-click fix: `.len() == 0` → `.is_empty()`, `== true`, `== None`, `if … { true } else { false }`, `.filter(…).next()` → `.find(…)`, `x + 0`, `x * -1` → `-x`, `std::u32::MAX` → `u32::MAX`, `3.14` → `PI`, `.unwrap_or_else(|| 0)` → `.unwrap_or(0)`, `.and_then(|x| Some(…))` → `.map(…)`, `match x { A => true, _ => false }` → `matches!`, `c >= 'a' && c <= 'z'` → `.is_ascii_lowercase()`, `println!("{}", x)` → `println!("{x}")`, `#[cfg(linux)]` → `#[cfg(target_os = "linux")]`, needless `return`, `&String`/`&Vec` as parameters, `let t = a; a = b; b = t;` → `std::mem::swap`, `let x; x = 5;` → `let x = 5;` and much more. Code with `#[allow(clippy::…)]`, macro-generated code and the body of `macro_rules!` are left alone. If you have Clippy installed, you can turn it on in the settings.

The groups are the same as in current Clippy. **Default** is always on. **Pedantic** (`clippy::pedantic`), **Nursery** (`clippy::nursery`, not fully mature yet) and **Restriction** (`clippy::restriction`, e.g. "no `unwrap()`", "no `println!`") are turned on in `Cargo.toml`, just like with Clippy:

```toml
[lints.clippy]
pedantic = "warn"      # all strict rules
unwrap_used = "warn"   # a single restriction
len_zero = "allow"     # turn one rule off
```

`#![warn(clippy::…)]` and `#![allow(clippy::…)]` work too: in `src/main.rs`/`src/lib.rs` for the whole project, at the top of any other file for just that file. If `Cargo.toml` has a `rust-version`, Syntax, like Clippy, suggests nothing that doesn't exist in that Rust version yet (e.g. `.is_some_and()` only from 1.70). Rules that contradict each other (`0u8` ↔ `0_u8`) stay quiet when both are only enabled through `restriction`.

```sh
git clone https://github.com/Smokey-thc/syntax.git
cd syntax
cargo build --release
```

Afterwards `syntax.exe` (the editor) and `syntax-check.exe` are in `target/release`.

To release an update: raise `version` in `Cargo.toml`, then run `powershell -ExecutionPolicy Bypass -File installer\bauen.ps1 -Server user@host`. It builds `Syntax-<version>.zip` and `version.json` and puts them on the web server; every running Syntax then offers the update. `Syntax-Setup.exe` always downloads the latest package, so it only needs a rebuild (`-Installer`, needs [Inno Setup 6](https://jrsoftware.org/isinfo.php)) when `installer/syntax.iss` changes.

The analyzer reads its knowledge base (`methoden.json`, `syntax.json` and `index.json` with the error code notes next to it) from `Documents\Rust Wissen Vault\_daten`. You can change the folder under **Settings › Analysis**. Without the knowledge base everything works except the explanations and autocomplete.

## Layout

| File | Contents |
|---|---|
| `src/main.rs` | Interface: editor, sidebars, settings, themes |
| `src/backend.rs` | Files, terminal, `cargo check`, Git, fixes, folder watcher |
| `src/analyse.rs` | Analyzer: explain lines, translate messages, suggestions |
| `src/englisch.rs` | English version of the explanations |
| `src/verstehen.rs`, `src/umbenennen.rs` | Code understander: exact types, renaming across files |
| `src/neu.rs` | Newest features; without this file Syntax builds the previous version (`build.rs`) |
| `src/plugins.rs` | Language plugins: download, colors, suggestions, indentation, running, checking |
| `plugins/` | The plugins, one JSON file per language. After a change raise its `version` and run `plugins\hochladen.ps1 -Server user@host` |
| `src/bin/syntax-check.rs` | The short problem list for people and AI |
| `website/` | The site at syntax-editor.app |

## Roadmap

- [ ] Load the knowledge base from a server: `api.syntax-editor.app`
- [ ] Find and explain mistakes in **Python**, **JavaScript** and **C#** as thoroughly as in Rust
- [ ] Legal notice and privacy policy for the website

## Credits

The idea for Syntax came up together with [@RaZeNMaster](https://github.com/RaZeNMaster). He builds his own project with it, and this one is mine.

## License

Syntax is licensed under the [PolyForm Noncommercial License 1.0.0](LICENSE.md).

- ✅ **Allowed:** use Syntax for free, read, change and share the code, for private projects, for learning, at schools and universities and in non-profit organizations
- ❌ **Not allowed:** any commercial use of Syntax or parts of it, i.e. selling it, building it into paid products or using it at a company for money
- Anyone who shares Syntax must include the license and the copyright notice

For commercial use, just ask.
