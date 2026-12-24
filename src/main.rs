#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui::{
    self, pos2, text::LayoutJob, vec2, Align, Align2, Color32, CornerRadius, FontId, Frame, Id,
    Key, KeyboardShortcut, Layout, Margin, Modifiers, Pos2, Rect, Response, RichText, ScrollArea,
    Sense, Shape, Stroke, TextEdit, TextFormat, Ui, UiBuilder, ViewportCommand,
};
use egui_phosphor::regular as ic;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};

mod analyse;
mod backend;
#[cfg(neu)]
mod neu;
mod plugins;
mod update;
use backend::{Msg, Problem};

const APP_NAME: &str = "Syntax";

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(APP_NAME)
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([720.0, 440.0])
            .with_decorations(false)
            .with_icon(std::sync::Arc::new(app_icon(128))),
        ..Default::default()
    };
    eframe::run_native(
        APP_NAME,
        options,
        Box::new(|cc| {
            let mut app = App::default();
            app.theme.apply(&cc.egui_ctx);
            app.load_settings(&cc.egui_ctx);
            apply_fonts(&cc.egui_ctx, &app.code_font, &app.ui_font);
            let ctx = cc.egui_ctx.clone();
            app.wake = std::sync::Arc::new(move || ctx.request_repaint());
            #[cfg(neu)]
            let _ = neu::WECKER.set(app.wake.clone());
            if let Some(dir) = plugin_ordner() {
                plugins::einlesen(&dir);
            }
            if app.update_beim_start {
                app.laden.suchen(true, app.wake.clone());
                app.update.suchen(true, app.wake.clone());
            }
            // syntax.exe <Ordner> öffnet den Ordner direkt
            if let Some(dir) = std::env::args().nth(1) {
                app.open_folder(&cc.egui_ctx, PathBuf::from(dir));
            }
            Ok(Box::new(app))
        }),
    )
}

//  Theme 

#[derive(Clone, Copy)]
struct Theme {
    dark: bool,
    chrome: Color32,
    editor: Color32,
    popup: Color32,
    border: Color32,
    input: Color32,
    hover: Color32,
    selected: Color32,
    fg: Color32,
    strong: Color32,
    dim: Color32,
    accent: Color32,
    on_accent: Color32, // Text auf Akzentflächen, hell oder dunkel je nach Akzent
    selection: Color32,
    line_hl: Color32,
    red: Color32,
    yellow: Color32,
    green: Color32,
    syn_keyword: Color32,
    syn_type: Color32,
    syn_func: Color32,
    syn_string: Color32,
    syn_number: Color32,
    syn_comment: Color32,
    syn_ident: Color32,
}

const fn hex(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// a nach b überblenden, t = 0 … 1
fn mix(a: u32, b: u32, t: f32) -> Color32 {
    let ch = |c: u32, s: u32| ((c >> s) & 255) as f32;
    let m = |s| (ch(a, s) + (ch(b, s) - ch(a, s)) * t).round() as u8;
    Color32::from_rgb(m(16), m(8), m(0))
}

/// Name, dunkel?, Hintergrund, Text, Akzent, Fehler-Rot, [Schlüsselwort, Typ, Funktion, Text, Zahl, Kommentar]
type ThemeSpec = (&'static str, bool, u32, u32, u32, u32, [u32; 6]);

const THEMES: &[ThemeSpec] = &[
    ("Syntax Dunkel", true, 0x1b1512, 0xd9d1cb, 0xe4521b, 0xff5a6e, [0xf2895a, 0xe9c58e, 0x8fcfd9, 0xadc97f, 0xd99ad3, 0x7a6d65]),
    ("Syntax Hell", false, 0xfbf9f7, 0x3a302b, 0xd2461a, 0xc8283f, [0xc2410c, 0x8a5a14, 0x1f6f80, 0x4d7a1e, 0x9a3f8f, 0x9b9088]),
    ("Glut", true, 0x1a0f10, 0xe8d6d4, 0xe5393b, 0xff8fa3, [0xff6b5b, 0xf4b183, 0xf7d794, 0xc3d88a, 0xe8a0bf, 0x7d6264]),
    ("Nachtlila", true, 0x16141c, 0xd6d3e0, 0xa277ff, 0xff6188, [0xb48cff, 0x8bd5ca, 0xe2b6ff, 0xa6da95, 0xf5a97f, 0x6e6a7c]),
    ("Amethyst Grau", true, 0x1e1d22, 0xd4d2da, 0x9d7cd8, 0xff6e86, [0xb79cf0, 0xc9c4d6, 0x9fb7e8, 0xb4cf96, 0xe4a7c5, 0x6f6c78]),
    ("Lavendel Hell", false, 0xf7f5fc, 0x3a3550, 0x7b5cd6, 0xc8283f, [0x6b3fd1, 0x2f6f8f, 0x8a3fa8, 0x3f7a2a, 0xb0471f, 0x9a95ad]),
    ("Mitternacht", true, 0x0f1420, 0xcdd6e6, 0x4c8dff, 0xff6b7d, [0x7aa2ff, 0x6fd3e0, 0xc7a6ff, 0x9fd28a, 0xf6b07a, 0x5c6880]),
    ("Ozean", true, 0x0e1a1f, 0xcfe3e6, 0x2bb3c0, 0xff7085, [0x45c8d4, 0x8fe0c4, 0x8cb8ff, 0xb8d98a, 0xf3b886, 0x5b7378]),
    ("Wald", true, 0x121a14, 0xd3e0d4, 0x5fbf77, 0xff6f7d, [0x7fd18f, 0xd8c58a, 0x8ec9d8, 0xb5d68a, 0xe8a87c, 0x637566]),
    ("Matcha", false, 0xf6f8f1, 0x2f3a2c, 0x4f8a3c, 0xc0392b, [0x3d7a2a, 0x7a5c14, 0x1f6f80, 0x6a7f1e, 0x9a3f6f, 0x8f9a88]),
    ("Graphit", true, 0x1c1c1e, 0xd0d0d2, 0xb0b0b5, 0xff6b6b, [0xe0e0e3, 0xb8b8bd, 0xc9c9ce, 0x9e9ea3, 0xd6d6da, 0x67676c]),
    ("OLED Schwarz", true, 0x000000, 0xd6d6d6, 0x7aa2ff, 0xff5f6d, [0x8fb0ff, 0x7fdbca, 0xd2a8ff, 0xa5d6a7, 0xffb38a, 0x5a5a5a]),
    ("Kirschblüte", true, 0x1d1519, 0xecd9e1, 0xff6fa8, 0xff8f6b, [0xff8fc0, 0xf2c6a0, 0xc6b0ff, 0xb9d99a, 0xffb0d0, 0x7b6770]),
    ("Rosé", false, 0xfbf5f6, 0x4a3238, 0xd24a7a, 0xb8322a, [0xb83a68, 0x8a5a14, 0x5a4fb0, 0x4d7a1e, 0xa0442a, 0xa8949a]),
    ("Sand", false, 0xf7f1e3, 0x433a2a, 0xb7791f, 0xb8322a, [0x9a5a0c, 0x6f5a1e, 0x2f6f8f, 0x5a7a1e, 0xa03f6f, 0xa39882]),
    ("Kaffee", true, 0x1f1915, 0xe2d5c6, 0xc8915a, 0xff6f6f, [0xd9a06a, 0xe6c79a, 0xa8c6d9, 0xb7c98a, 0xd8a0b8, 0x7a6b5e]),
    ("Fjord", true, 0x2a2f3a, 0xd8dee9, 0x88c0d0, 0xe6828c, [0x93b4d6, 0x8fcfbb, 0x9fc7e0, 0xb2cf9a, 0xc8a2c8, 0x6d7688]),
    ("Polar", false, 0xf5f7fa, 0x2c3440, 0x3d6fd9, 0xc8283f, [0x2f5fc4, 0x1f7a80, 0x7a3fb0, 0x3f7a2a, 0xb05a1f, 0x8d96a3]),
    ("Neon", true, 0x0d0b14, 0xe6e1ff, 0x39ffb6, 0xff5c8a, [0xff6ad5, 0x39ffb6, 0x7ad7ff, 0xd5ff6a, 0xffb86a, 0x5f5880]),
    ("Sonnenuntergang", true, 0x1e1420, 0xf0dde0, 0xff8a5c, 0xff5c7a, [0xff9f6e, 0xffcf7a, 0xd6a0ff, 0xc5d98a, 0xff8fb0, 0x7a6478]),
    ("Papier", false, 0xffffff, 0x2b2b2b, 0x3b3b3b, 0xc0392b, [0x1f1f1f, 0x4a4a4a, 0x2b2b2b, 0x6a6a6a, 0x555555, 0xa0a0a0]),
];

impl Theme {
    /// Ganzes Schema aus wenigen Grundfarben; Flächen und Rahmen werden daraus gemischt.
    fn build(spec: &ThemeSpec) -> Theme {
        let &(_, dark, bg, fg, accent, red, [kw, ty, func, string, num, comment]) = spec;
        let (white, black) = (0xffffff, 0x000000);
        let lum = |c: u32| 0.299 * ((c >> 16) & 255) as f32 + 0.587 * ((c >> 8) & 255) as f32 + 0.114 * (c & 255) as f32;
        Theme {
            dark,
            chrome: if dark { mix(bg, black, 0.25) } else { mix(bg, black, 0.035) },
            editor: hex(bg),
            popup: if dark { mix(bg, fg, 0.07) } else { mix(bg, white, 0.7) },
            border: mix(bg, fg, 0.07),
            input: if dark { mix(bg, fg, 0.07) } else { mix(bg, white, 0.8) },
            hover: mix(bg, fg, 0.07),
            selected: mix(bg, fg, 0.14),
            fg: hex(fg),
            strong: mix(fg, if dark { white } else { black }, 0.7),
            dim: mix(fg, bg, 0.4),
            accent: hex(accent),
            on_accent: if lum(accent) > 150.0 { hex(0x141414) } else { Color32::WHITE },
            selection: mix(bg, accent, if dark { 0.32 } else { 0.25 }),
            line_hl: mix(bg, fg, 0.04),
            red: hex(red),
            yellow: if dark { hex(0xe9b965) } else { hex(0x8c5a00) },
            green: if dark { hex(0x93c58c) } else { hex(0x3d7a3a) },
            syn_keyword: hex(kw),
            syn_type: hex(ty),
            syn_func: hex(func),
            syn_string: hex(string),
            syn_number: hex(num),
            syn_comment: hex(comment),
            syn_ident: hex(fg),
        }
    }

    fn named(name: &str) -> Option<Theme> {
        THEMES.iter().find(|s| s.0 == name).map(Theme::build)
    }

    fn apply(&self, ctx: &egui::Context) {
        ctx.set_theme(if self.dark { egui::Theme::Dark } else { egui::Theme::Light });
        ctx.all_styles_mut(|s| {
            let v = &mut s.visuals;
            v.panel_fill = self.chrome;
            v.window_fill = self.popup;
            v.window_stroke = Stroke::new(1.0_f32, self.border);
            v.window_corner_radius = CornerRadius::same(10);
            v.menu_corner_radius = CornerRadius::same(8);
            v.extreme_bg_color = self.input;
            v.text_edit_bg_color = Some(self.input);
            v.selection.bg_fill = self.selection;
            v.selection.stroke = Stroke::new(1.0_f32, self.accent);
            v.hyperlink_color = self.accent;
            v.text_cursor.stroke = Stroke::new(1.5_f32, self.fg);
            let w = &mut v.widgets;
            w.noninteractive.bg_stroke = Stroke::new(1.0_f32, self.border);
            w.noninteractive.fg_stroke = Stroke::new(1.0_f32, self.fg);
            for (st, fill, fg) in [
                (&mut w.inactive, self.input, self.fg),
                (&mut w.hovered, self.hover, self.strong),
                (&mut w.active, self.selected, self.strong),
                (&mut w.open, self.selected, self.strong),
            ] {
                st.weak_bg_fill = fill;
                st.bg_fill = fill;
                st.bg_stroke = Stroke::NONE; // Flächen statt Rahmen, wirkt ruhiger
                st.fg_stroke = Stroke::new(1.0_f32, fg);
                st.corner_radius = CornerRadius::same(6);
                st.expansion = 0.0;
            }
            s.spacing.item_spacing = vec2(6.0, 4.0);
            s.spacing.button_padding = vec2(8.0, 4.0);
            s.interaction.selectable_labels = false;
        });
    }

    fn token(&self, k: Tok) -> Color32 {
        match k {
            Tok::Plain => self.fg,
            Tok::Ident => self.syn_ident,
            Tok::Keyword => self.syn_keyword,
            Tok::Type => self.syn_type,
            Tok::Func => self.syn_func,
            Tok::Str => self.syn_string,
            Tok::Num => self.syn_number,
            Tok::Comment => self.syn_comment,
        }
    }
}

//  Zustand 

struct File {
    path: String, // relativ zum geöffneten Ordner, mit '/'
    text: String,
    saved: String,
    crlf: bool,    // beim Speichern wieder \r\n schreiben
    on_disk: bool, // false = neu angelegt, noch nie gespeichert
}

impl File {
    fn new(path: &str, text: &str) -> Self {
        Self { path: path.into(), text: text.into(), saved: text.into(), crlf: false, on_disk: false }
    }
    fn name(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or(&self.path)
    }
    fn dirty(&self) -> bool {
        self.text != self.saved || !self.on_disk
    }
}

// Diese drei Listen sind am Anfang leer. Deine Logik füllt sie später,
// die Oberfläche zeigt dann automatisch alles an.

#[allow(dead_code)]
struct Change {
    path: String,
    kind: char, // 'M' = geändert, 'U' = neu
    staged: bool,
}

#[allow(dead_code)]
#[derive(Clone, Copy, PartialEq)]
enum STab {
    Look,
    Analyse,
    Keys,
    Language,
    Github,
}

#[derive(Clone, Copy, PartialEq)]
enum View {
    Explorer,
    Search,
    Git,
    Analyze,
    Extensions,
}

#[derive(Clone, Copy, PartialEq)]
enum PanelTab {
    Problems,
    Output,
    Terminal,
}

/// Alles, was Menüs, Shortcuts und Befehlspalette auslösen können.
#[derive(Clone, Copy, PartialEq)]
enum Action {
    NewFile,
    OpenFolder,
    CloseFolder,
    Save,
    CloseTab,
    Run,
    Test,
    #[cfg(neu)]
    RenameSymbol,
    ToggleSidebar,
    TogglePanel,
    ToggleMinimap,
    ToggleTheme,
    ShowView(View),
    ShowTerminal,
    QuickOpen,
    Commands,
    FontBigger,
    FontSmaller,
    OpenFile(usize, Option<usize>),
    Duplicate(usize),
    StartRename(usize),
    AskDelete(usize),
    Find,
    OpenSettings,
    ToggleExplain,
    FixProblem(usize),
    FixAll,
    GitPush,
    GitPull,
    CheckUpdate,
    InstallUpdate,
    Quit,
}

/// Eingesetzte Änderungen, die zurückgenommen werden, wenn der nächste Check mehr Fehler findet
struct Rueckweg {
    /// (Datei, alter Text, neuer Text)
    dateien: Vec<(String, String, String)>,
    /// Fehler vorher: in der einen Datei, bei `ganz` im ganzen Projekt
    vorher: usize,
    /// bis zu welcher Stufe neue Fehler zählen, siehe `backend::zaehlt`
    stufe: u8,
    ganz: bool,
}

/// Nach "Beheben" noch offen: was die Korrektur nach sich zieht, setzt Syntax nach dem nächsten Check mit ein
struct Folge {
    runden: u8,
    /// Fehler von vorher (Datei, Zeile Code): die hat keiner angeklickt. None = "Alle beheben"
    bekannt: Option<HashSet<(String, String)>>,
}

/// Name, was er tut, ist es eine Methode (bekommt Klammern)
type Vorschlag = (String, String, bool);

/// Offener Dialog "Namen überall umbenennen"
#[cfg(neu)]
struct Umbenennen {
    datei: String,
    byte: usize,
    alt: String,
    neu: String,
    fehler: Option<&'static str>,
    frisch: bool,
}

/// Geplante Plugins (Symbol, Name, Beschreibung) – kommen später vom Server
const PLUGINS: &[(&str, &str, &str)] = &[
    (ic::GEAR_SIX, "TOML", "Hilfe für Cargo.toml und Konfigurationen"),
    (ic::MARKDOWN_LOGO, "Markdown", "Vorschau für README und Notizen"),
    (ic::BRACKETS_CURLY, "JSON", "Hervorhebung und Formatieren"),
    (ic::PALETTE, "Farbschemas", "Mehr Schemas aus der Community"),
];

const CODE_FONTS: &[(&str, &str)] = &[
    ("Standard (Hack)", ""),
    ("Cascadia Code", "CascadiaCode.ttf"),
    ("Cascadia Mono", "CascadiaMono.ttf"),
    ("Consolas", "consola.ttf"),
    ("Lucida Console", "lucon.ttf"),
    ("Courier New", "cour.ttf"),
];

const UI_FONTS: &[(&str, &str)] = &[
    ("Standard (Ubuntu)", ""),
    ("Segoe UI", "segoeui.ttf"),
    ("Arial", "arial.ttf"),
    ("Calibri", "calibri.ttf"),
    ("Verdana", "verdana.ttf"),
];

fn font_file(file: &str) -> PathBuf {
    let win = std::env::var_os("WINDIR").map_or_else(|| PathBuf::from("C:\\Windows"), PathBuf::from);
    win.join("Fonts").join(file)
}

/// Schriften setzen: Systemschrift vorne, eingebaute als Ersatz, Phosphor für Symbole.
fn apply_fonts(ctx: &egui::Context, code: &str, ui_font: &str) {
    let mut fonts = egui::FontDefinitions::default();
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    for (key, list, family, name) in [("code", CODE_FONTS, egui::FontFamily::Monospace, code), ("ui", UI_FONTS, egui::FontFamily::Proportional, ui_font)] {
        let Some((_, file)) = list.iter().find(|f| f.0 == name).filter(|f| !f.1.is_empty()) else { continue };
        let Ok(bytes) = std::fs::read(font_file(file)) else { continue };
        fonts.font_data.insert(key.into(), std::sync::Arc::new(egui::FontData::from_owned(bytes)));
        fonts.families.entry(family).or_default().insert(0, key.into());
    }
    ctx.set_fonts(fonts);
}

/// Standard-Ordner der Rust-Datenbank: Dokumente\Rust Wissen Vault\_daten des angemeldeten Nutzers
fn db_default() -> String {
    analyse::Wissen::standard_ordner().display().to_string()
}

// ── Sprache ──
static ENGLISH: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn english() -> bool {
    ENGLISH.load(std::sync::atomic::Ordering::Relaxed)
}

/// Oberflächentext in der gewählten Sprache; unbekannte Texte bleiben deutsch.
fn tr(de: &str) -> &str {
    if !english() {
        return de;
    }
    EN.iter().find(|(d, _)| *d == de).map_or(de, |(_, e)| *e)
}

/// Wie `tr` für zusammengesetzte Meldungen: "Löschen fehlgeschlagen: <Grund>"
fn uebersetzt(msg: &str) -> String {
    match msg.split_once(": ") {
        Some((a, b)) if english() => format!("{}: {}", tr(a), tr(b)),
        _ => tr(msg).to_owned(),
    }
}

/// Rust-Meldung: auf Deutsch übersetzt, wenn bekannt und Deutsch eingestellt ist
fn meldung(msg: &str) -> String {
    if english() { uebersetzt(&analyse::englisch(msg)) } else { analyse::deutsch(msg).or_else(|| plugins::deutsch(msg)).unwrap_or_else(|| msg.to_owned()) }
}

/// Englische Oberfläche: (deutsch, englisch)
const EN: &[(&str, &str)] = &[
    ("Projekt wird geladen …", "Loading project …"),
    ("Typ", "Type"), ("Ohne & und &mut", "Without & and &mut"),
    ("Einstellungen", "Settings"), ("Zurück (Esc)", "Back (Esc)"), ("Oberfläche", "Appearance"), ("Analyse", "Analysis"),
    ("Tastenkürzel", "Shortcuts"), ("Sprache", "Language"), ("Farbschema", "Color theme"), ("Schrift", "Font"),
    ("Farben und Schrift. Alles gilt sofort.", "Colors and fonts. Applies instantly."),
    ("Schriftgröße", "Font size"), ("Größe im Code (Strg + Mausrad geht auch)", "Code size (Ctrl + mouse wheel works too)"),
    ("Code-Schrift", "Code font"), ("Für den Editor", "For the editor"), ("Oberflächen-Schrift", "Interface font"),
    ("Für Menüs und Texte", "For menus and text"), ("Ansicht", "View"), ("Minimap", "Minimap"),
    ("Kleine Übersicht rechts neben dem Code", "Small overview next to the code"),
    ("Wie Syntax deinen Code prüft und erklärt.", "How Syntax checks and explains your code."), ("Prüfen", "Checking"),
    ("Clippy zusätzlich nutzen", "Also use Clippy"),
    ("Syntax prüft den Stil schon selbst. Mit Clippy (falls installiert) kommen noch viele Regeln dazu", "Syntax already checks style itself. Clippy (if installed) adds many more rules"),
    ("Erklär-Hinweise im Code", "Explanation hints in code"), ("Graue Erklärung hinter der Zeile, nie in der Datei", "Grey note after the line, never in the file"),
    ("Rust-Datenbank", "Rust database"), (" (in Syntax eingebaut)", " (built into Syntax)"), ("Ordner mit methoden.json und syntax.json", "Folder with methoden.json and syntax.json"),
    ("Neu laden", "Reload"), ("Funktionen geladen", "functions loaded"),
    ("Später kommt die Datenbank von api.syntax-editor.app.", "Later the database comes from api.syntax-editor.app."),
    ("Klick auf ein Kürzel und drück die neue Kombi. Esc bricht ab.", "Click a shortcut and press the new keys. Esc cancels."),
    ("Drück eine Taste …", "Press a key …"), ("Kürzel entfernen", "Remove shortcut"), ("Alle Tastenkürzel zurücksetzen", "Reset all shortcuts"),
    ("Sprache der Oberfläche und der Fehlermeldungen.", "Language of the interface and error messages."),
    ("Anmelden und pushen. Syntax speichert kein Passwort.", "Sign in and push. Syntax stores no password."),
    ("Anmelden", "Sign in"), ("Mit GitHub anmelden", "Sign in with GitHub"),
    ("Öffnet den Browser. Die Anmeldung bewahrt Windows sicher auf (Git Credential Manager).", "Opens the browser. Windows keeps the login safe (Git Credential Manager)."),
    ("Dein Name in Commits", "Your name in commits"), ("E-Mail", "Email"), ("Speichern", "Save"), ("Gespeichert", "Saved"),
    ("Dieses Projekt", "This project"), ("Öffne zuerst einen Ordner.", "Open a folder first."),
    ("Der Ordner ist noch kein Git-Repository.", "This folder is not a Git repository yet."), ("Git-Repository anlegen", "Create Git repository"),
    ("GitHub-Adresse (origin)", "GitHub address (origin)"), ("Adresse speichern", "Save address"),
    ("Der Ordner ist kein Git-Repository", "This folder is not a Git repository"),
    ("Plugins suchen", "Search plugins"), ("Geplant, kommt später von unserem Server", "Planned, coming later from our server"),
    ("bald", "soon"), 
    ("Plugin laden", "Install plugin"), ("Plugin entfernen", "Remove plugin"), ("Plugin aktualisieren", "Update plugin"), ("Braucht ein neueres Syntax", "Needs a newer Syntax"),
    ("Plugins konnten nicht geladen werden", "Plugins could not be loaded"), ("Plugins werden gesucht …", "Looking for plugins …"), ("Neu suchen", "Search again"),
    ("die Prüfsumme passt nicht, das Plugin wurde nicht installiert", "the checksum doesn't match, the plugin was not installed"),
    ("das Plugin ist kaputt oder braucht ein neueres Syntax", "the plugin is broken or needs a newer Syntax"), ("index.json ist unvollständig", "index.json is incomplete"),
    ("Dafür gibt es ein Plugin, unten in der Leiste laden", "There is a plugin for this, install it from the bar below"),
    ("Schlüsselwort", "keyword"), ("eingebaut", "built in"), ("aus dieser Datei", "from this file"), ("Diese Sprache kann Syntax noch nicht starten", "Syntax can't run this language yet"),
    ("Eingabe für das laufende Programm", "Input for the running program"),
    ("Hilfe für Cargo.toml und Konfigurationen", "Help for Cargo.toml and config files"), ("Vorschau für README und Notizen", "Preview for README and notes"),
    ("Hervorhebung und Formatieren", "Highlighting and formatting"), ("Mehr Schemas aus der Community", "More themes from the community"),
    ("Noch keine Dateien", "No files yet"), ("Ordner öffnen", "Open folder"), ("Neue Datei", "New file"), ("name  (wird .rs)", "name  (becomes .rs)"),
    ("Das ist kein gültiger Dateiname", "That is not a valid file name"), ("Den Namen gibt's hier schon", "That name already exists"),
    ("Konnte nicht angelegt werden", "Could not be created"), ("gibt es im Ordner schon, erst umbenennen", "already exists in the folder, rename it first"),
    ("Update auf", "Update to"), ("Lädt das Update und startet Syntax mit deinem Projekt neu", "Downloads the update and restarts Syntax with your project"),
    ("Update wird geladen …", "Downloading update …"), ("Update fehlgeschlagen", "Update failed"), ("Syntax ist aktuell", "Syntax is up to date"),
    ("Beim Start nach Updates suchen", "Check for updates at start"), ("Fragt nur syntax-editor.app nach der neuesten Version", "Only asks syntax-editor.app for the latest version"),
    ("Projekt schließen", "Close project"), ("Anderes Projekt öffnen (Strg+O)", "Open another project (Ctrl+O)"), ("Hinweise im Code", "Hints in code"),
    ("Erklärungen stehen grau hinter der Zeile und landen nie in der Datei.", "Explanations appear in grey after the line and never go into the file."),
    ("Rust-Datenbank nicht gefunden:", "Rust database not found:"), ("Ordner in Einstellungen › Analyse ändern.", "Change the folder in Settings › Analysis."),
    ("Öffne eine Datei und klick in eine Zeile.", "Open a file and click a line."), ("Zeile", "Line"), ("Zeilen", "Lines"),
    ("Hier gibt's nichts zu erklären.", "Nothing to explain here."), ("Probleme in dieser Datei", "Problems in this file"),
    ("Beheben", "Fix"), ("Erst speichern, dann beheben", "Save first, then fix"), ("erst speichern, dann beheben", "save first, then fix"),
    ("Behoben in", "Fixed in"), ("Datei", "file"), ("Keine sicheren Korrekturen gefunden", "No safe fixes found"),
    ("wurde außerhalb geändert, deine Änderungen sind noch nicht gespeichert", "changed on disk, your changes are not saved yet"),
    ("wurde außerhalb gelöscht, deine Änderungen sind noch offen", "was deleted on disk, your changes are still open"),
    ("↑↓ oder Maus wählen · Enter/Tab/Klick einsetzen · Esc schließen", "↑↓ or mouse to pick · Enter/Tab/click to insert · Esc to close"),
    ("↑↓ wählen · Enter/Tab einsetzen · Esc schließen", "↑↓ choose · Enter/Tab insert · Esc close"),
    ("Kein Cargo-Projekt gefunden: öffne den Ordner mit der Cargo.toml, dann prüft Syntax beim Speichern.", "No Cargo project found: open the folder with Cargo.toml, then Syntax checks on save."),
    ("prüft …", "checking …"), ("Alle beheben", "Fix all"),
    ("Setzt alle Korrekturen ein. Was danach nicht mehr kompiliert, nimmt Syntax zurück.", "Applies all fixes. Anything that breaks the build is undone."),
    ("wird gerade neu geprüft, gleich nochmal versuchen", "is being rechecked, try again in a moment"),
    ("Zurückgenommen: es hätte neue Fehler gemacht", "Undone: it would have caused new errors"),
    ("Nichts, was Syntax selbst beheben kann", "Nothing Syntax can fix by itself"), ("kein Cargo-Projekt", "no Cargo project"),
    ("Beim Speichern formatieren", "Format on save"), ("Wie cargo fmt, mit den Regeln aus deiner rustfmt.toml", "Like cargo fmt, using the rules in your rustfmt.toml"),
    ("rustfmt konnte nicht gestartet werden", "rustfmt could not be started"), ("Tests starten", "Run tests"), ("Starten", "Run"),
    ("Überall umbenennen", "Rename everywhere"), ("Neuer Name", "New name"), ("Umbenennen", "Rename"), ("Abbrechen", "Cancel"),
    ("Setz den Cursor auf einen Namen", "Put the cursor on a name"), ("Diese Datei gehört nicht zum Projekt", "This file is not part of the project"),
    ("Dieser Name lässt sich nicht umbenennen", "This name cannot be renamed"), ("Das ist kein gültiger Name in Rust", "That is not a valid name in Rust"),
    ("Den neuen Namen gibt es hier schon", "The new name is already in use here"), ("Dieser Name kommt nicht aus deinem Projekt", "This name does not come from your project"),
    ("Diese Variable kommt aus einem Makro", "This variable comes from a macro"),
    ("Den Namen gibt es mehrmals im Projekt, welcher gemeint ist, steht nicht sicher fest", "This name exists more than once in the project, which one is meant is not certain"),
    ("Zu welchem Typ der Name hier gehört, steht nicht sicher fest", "It is not certain which type this name belongs to"),
    ("Die Methode gehört zu einem Trait, der nicht aus deinem Projekt kommt", "This method belongs to a trait from outside your project"),
    ("An einer anderen Stelle steht nicht sicher fest, ob derselbe Name gemeint ist", "In another place it is not certain whether the same name is meant"),
    ("Ein Attribut an der Funktion benutzt ihren Namen, Umbenennen könnte das Verhalten ändern", "An attribute on the function uses its name, renaming could change behavior"),
    ("Der Typ hat ein derive (z. B. serde), das den Namen nach außen benutzt, Umbenennen könnte das Verhalten ändern", "The type has a derive (e.g. serde) that exposes this name, renaming could change behavior"),
    ("Ohne Cargo-Projekt kann Syntax nicht prüfen, ob das Umbenennen stimmt", "Without a Cargo project, Syntax cannot check that the rename is right"),
    ("Der Name steht auch in anderen Paketen dieses Workspace", "The name is also used in other packages of this workspace"),
    ("Erst die Fehler im Projekt beheben, sonst kann Syntax nicht prüfen, ob das Umbenennen stimmt", "Fix the errors in the project first, otherwise Syntax cannot check that the rename is right"),
    ("Speichern ging nicht, es bleibt beim alten Namen", "Saving failed, the old name stays"),
    ("Kein Cargo-Projekt", "No Cargo project"), ("Im geöffneten Ordner ist kein Cargo-Projekt", "The open folder has no Cargo project"),
    ("Ordner nicht gefunden", "Folder not found"), ("Konnte nicht starten", "Could not start"),
    ("Es läuft noch ein Befehl. Erst oben rechts abbrechen.", "A command is still running. Stop it at the top right first."),
    ("Fertig", "Done"), ("Beendet mit Code", "Exited with code"), ("Abgebrochen", "Canceled"), ("Dateien geladen", "files loaded"),
    ("Ordner zum Speichern wählen", "Choose a folder to save in"), ("konnte nicht gespeichert werden", "could not be saved"), ("schreibgeschützt", "read-only"),
    ("cargo check läuft …", "cargo check is running …"), ("cargo check ist fehlgeschlagen", "cargo check failed"),
    ("cargo konnte nicht gestartet werden (ist Rust installiert?)", "cargo could not be started (is Rust installed?)"), ("git ist fehlgeschlagen", "git failed"),
    ("version.json ist unvollständig", "version.json is incomplete"), ("die Prüfsumme passt nicht, das Update wurde nicht installiert", "the checksum does not match, the update was not installed"),
    ("die Prüfsumme ließ sich nicht berechnen", "the checksum could not be calculated"),
    ("1 Datei ist nicht gespeichert", "1 file is not saved"), ("Dateien sind nicht gespeichert", "files are not saved"),
    ("Vor dem Beenden speichern?", "Save before quitting?"), ("Vorher speichern?", "Save first?"), ("Nicht speichern", "Don't save"),
    ("Umbenennen fehlgeschlagen", "Renaming failed"), ("Löschen fehlgeschlagen", "Deleting failed"), ("Löschen", "Delete"),
    ("Das kannst du nicht rückgängig machen.", "You cannot undo this."),
    ("Schließen", "Close"), ("Maximieren", "Maximize"), ("Minimieren", "Minimize"), ("Panel (Strg+J)", "Panel (Ctrl+J)"), ("Seitenleiste (Strg+B)", "Sidebar (Ctrl+B)"),
    ("Strg+P  ·  Befehle: Strg+Umschalt+P", "Ctrl+P  ·  Commands: Ctrl+Shift+P"), ("Datei oder Befehl suchen", "Search files or commands"),
    ("Einstellungen (Strg+,)", "Settings (Ctrl+,)"), ("Spalte", "Column"), ("Nur Text", "Plain text"), ("Strg+", "Ctrl+"), ("Umschalt+", "Shift+"),
    ("Ordner einklappen", "Collapse folders"), ("Neue Rust-Datei", "New Rust file"), ("Duplizieren", "Duplicate"), ("Pfad kopieren", "Copy path"),
    ("Suchen", "Search"), ("Groß-/Kleinschreibung", "Match case"), ("Keine Ergebnisse", "No results"), ("1 Zeile gefunden", "1 line found"), ("Zeilen gefunden", "lines found"),
    ("Erst einen Ordner öffnen", "Open a folder first"), ("Commit-Nachricht", "Commit message"), ("Erst Nachricht schreiben und was bereitstellen", "Write a message and stage something first"),
    ("Commit erstellt", "Commit created"), ("Bereitgestellt", "Staged"), ("Änderungen", "Changes"), ("Zurücknehmen", "Unstage"), ("Bereitstellen", "Stage"), ("Keine Änderungen", "No changes"),
    ("Panel schließen", "Close panel"), ("Befehl abbrechen", "Stop command"), ("Terminal leeren", "Clear terminal"),
    ("Noch keine Ausgabe", "No output yet"), ("Keine Probleme gefunden", "No problems found"),
    ("Ungültig", "Invalid"), ("von", "of"), ("Ersetzen umschalten", "Toggle replace"), ("Suchen (⇅ für Verlauf)", "Find (⇅ for history)"),
    ("Groß-/Kleinschreibung beachten (Alt+C)", "Match case (Alt+C)"), ("Nur ganzes Wort suchen (Alt+W)", "Match whole word (Alt+W)"), ("Regulären Ausdruck verwenden (Alt+R)", "Use regular expression (Alt+R)"),
    ("Vorheriger Treffer (Umschalt+Enter)", "Previous match (Shift+Enter)"), ("Nächster Treffer (Enter)", "Next match (Enter)"), ("In Auswahl suchen (Alt+L)", "Find in selection (Alt+L)"), ("Schließen (Esc)", "Close (Esc)"),
    ("Fehlermeldungen werden ins Deutsche übersetzt", "Error messages are translated into German"),
    ("Alle Befehle anzeigen", "Show all commands"), ("Zu Datei wechseln", "Go to file"), ("Datei suchen, > für Befehle", "Search files, > for commands"), ("Keine Treffer", "No matches"), ("Farbschemas", "Color themes"),
    // Befehle
    ("Datei: Neue Datei", "File: New file"), ("Datei: Ordner öffnen …", "File: Open folder …"), ("Datei: Projekt schließen", "File: Close project"), ("Datei: Speichern", "File: Save"),
    ("Datei: Editor schließen", "File: Close editor"), ("Gehe zu: Datei …", "Go to: File …"), ("Gehe zu: Alle Befehle", "Go to: All commands"), ("Editor: Suchen", "Editor: Find"),
    ("Ausführen: Starten", "Run: Start"), ("Ausführen: Tests", "Run: Tests"), ("Editor: Namen überall umbenennen", "Editor: Rename everywhere"),
    ("Anzeigen: Dateien", "Show: Files"), ("Anzeigen: Suche", "Show: Search"), ("Anzeigen: Git", "Show: Git"), ("Anzeigen: Analyse", "Show: Analysis"), ("Anzeigen: Plugins", "Show: Plugins"), ("Anzeigen: Terminal", "Show: Terminal"),
    ("Anzeigen: Seitenleiste umschalten", "Show: Toggle sidebar"), ("Anzeigen: Panel umschalten", "Show: Toggle panel"), ("Anzeigen: Minimap umschalten", "Show: Toggle minimap"),
    ("Einstellungen: Öffnen", "Settings: Open"), ("Analyse: Hinweise im Code an/aus", "Analysis: Toggle hints in code"), ("Probleme: Alle beheben", "Problems: Fix all"),
    ("Git: Push (hochladen)", "Git: Push (upload)"), ("Git: Pull (holen)", "Git: Pull (fetch)"), ("Einstellungen: Hell/Dunkel wechseln", "Settings: Toggle light/dark"),
    ("Editor: Schrift vergrößern", "Editor: Increase font size"), ("Editor: Schrift verkleinern", "Editor: Decrease font size"),
    ("Anwendung: Nach Updates suchen", "Application: Check for updates"), ("Anwendung: Beenden", "Application: Quit"),
    // Farbschemas
    ("Syntax Dunkel", "Syntax Dark"), ("Syntax Hell", "Syntax Light"), ("Glut", "Ember"), ("Nachtlila", "Night Purple"), ("Amethyst Grau", "Amethyst Grey"), ("Lavendel Hell", "Lavender Light"),
    ("Mitternacht", "Midnight"), ("Ozean", "Ocean"), ("Wald", "Forest"), ("Graphit", "Graphite"), ("OLED Schwarz", "OLED Black"), ("Kirschblüte", "Cherry Blossom"),
    ("Kaffee", "Coffee"), ("Sonnenuntergang", "Sunset"), ("Papier", "Paper"),
    ("Dateien", "Files"), ("Suche", "Search"), ("Probleme", "Problems"), ("Ausgabe", "Output"),
];

/// Befehlspalette und Tastenkürzel-Liste in den Einstellungen; der Name ist auch der Schlüssel in settings.json.
const COMMANDS: &[(&str, Action)] = &[
    ("Datei: Neue Datei", Action::NewFile),
    ("Datei: Ordner öffnen …", Action::OpenFolder),
    ("Datei: Projekt schließen", Action::CloseFolder),
    ("Datei: Speichern", Action::Save),
    ("Datei: Editor schließen", Action::CloseTab),
    ("Gehe zu: Datei …", Action::QuickOpen),
    ("Gehe zu: Alle Befehle", Action::Commands),
    ("Editor: Suchen", Action::Find),
    ("Ausführen: Starten", Action::Run),
    ("Ausführen: Tests", Action::Test),
    #[cfg(neu)]
    ("Editor: Namen überall umbenennen", Action::RenameSymbol),
    ("Anzeigen: Dateien", Action::ShowView(View::Explorer)),
    ("Anzeigen: Suche", Action::ShowView(View::Search)),
    ("Anzeigen: Git", Action::ShowView(View::Git)),
    ("Anzeigen: Analyse", Action::ShowView(View::Analyze)),
    ("Anzeigen: Plugins", Action::ShowView(View::Extensions)),
    ("Anzeigen: Terminal", Action::ShowTerminal),
    ("Anzeigen: Seitenleiste umschalten", Action::ToggleSidebar),
    ("Anzeigen: Panel umschalten", Action::TogglePanel),
    ("Anzeigen: Minimap umschalten", Action::ToggleMinimap),
    ("Einstellungen: Öffnen", Action::OpenSettings),
    ("Analyse: Hinweise im Code an/aus", Action::ToggleExplain),
    ("Probleme: Alle beheben", Action::FixAll),
    ("Git: Push (hochladen)", Action::GitPush),
    ("Git: Pull (holen)", Action::GitPull),
    ("Einstellungen: Hell/Dunkel wechseln", Action::ToggleTheme),
    ("Editor: Schrift vergrößern", Action::FontBigger),
    ("Editor: Schrift verkleinern", Action::FontSmaller),
    ("Anwendung: Nach Updates suchen", Action::CheckUpdate),
    ("Anwendung: Beenden", Action::Quit),
];

fn default_keys() -> Vec<(Action, KeyboardShortcut)> {
    const C: Modifiers = Modifiers::COMMAND;
    const CS: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);
    [
        (CS, Key::P, Action::Commands),
        (CS, Key::E, Action::ShowView(View::Explorer)),
        (CS, Key::F, Action::ShowView(View::Search)),
        (CS, Key::G, Action::ShowView(View::Git)),
        (CS, Key::X, Action::ShowView(View::Extensions)),
        (C, Key::P, Action::QuickOpen),
        (C, Key::N, Action::NewFile),
        (C, Key::O, Action::OpenFolder),
        (C, Key::F, Action::Find),
        (C, Key::S, Action::Save),
        (C, Key::W, Action::CloseTab),
        (C, Key::B, Action::ToggleSidebar),
        (C, Key::J, Action::TogglePanel),
        (C, Key::Comma, Action::OpenSettings),
        (C, Key::E, Action::ToggleExplain),
        (Modifiers::NONE, Key::F5, Action::Run),
        (Modifiers::NONE, Key::F6, Action::Test),
        #[cfg(neu)]
        (Modifiers::NONE, Key::F2, Action::RenameSymbol),
    ]
    .into_iter()
    .map(|(m, k, a)| (a, KeyboardShortcut::new(m, k)))
    .collect()
}

/// "Strg+Umschalt+P"
fn key_text(s: &KeyboardShortcut) -> String {
    let m = s.modifiers;
    let mut out = String::new();
    for (on, name) in [(m.command || m.ctrl, "Strg+"), (m.alt, "Alt+"), (m.shift, "Umschalt+")] {
        if on {
            out += tr(name);
        }
    }
    out + s.logical_key.symbol_or_name()
}

fn keys_to_json(keys: &[(Action, KeyboardShortcut)]) -> serde_json::Value {
    let list = keys.iter().filter_map(|(a, s)| {
        let name = COMMANDS.iter().find(|c| c.1 == *a)?.0;
        let m = s.modifiers;
        let mods = u8::from(m.command || m.ctrl) | u8::from(m.shift) << 1 | u8::from(m.alt) << 2;
        Some(serde_json::json!({ "action": name, "key": s.logical_key.name(), "mods": mods }))
    });
    serde_json::Value::Array(list.collect())
}

fn keys_from_json(v: &serde_json::Value) -> Vec<(Action, KeyboardShortcut)> {
    let list = v.as_array().map(Vec::as_slice).unwrap_or_default();
    list.iter()
        .filter_map(|e| {
            let a = COMMANDS.iter().find(|c| e["action"] == c.0)?.1;
            let key = Key::from_name(e["key"].as_str()?)?;
            let bits = e["mods"].as_u64().unwrap_or(0);
            let mut m = Modifiers::NONE;
            for (bit, flag) in [(1, Modifiers::COMMAND), (2, Modifiers::SHIFT), (4, Modifiers::ALT)] {
                if bits & bit != 0 {
                    m = m.plus(flag);
                }
            }
            Some((a, KeyboardShortcut::new(m, key)))
        })
        .collect()
}

fn settings_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("Syntax").join("settings.json"))
}

/// Hier liegen die geladenen Sprach-Plugins
fn plugin_ordner() -> Option<PathBuf> {
    settings_path().map(|p| p.with_file_name("plugins"))
}

struct App {
    laden: plugins::Laden, // Sprach-Plugins auf dem Server
    theme: Theme,
    theme_name: String,
    keys: Vec<(Action, KeyboardShortcut)>, // änderbar auf der Einstellungsseite
    recording: Option<Action>,             // wartet auf die neue Tastenkombi
    settings: bool,                        // Einstellungsseite statt Editor
    settings_tab: STab,
    code_font: String,
    ui_font: String,
    git_name: String,
    git_email: String,
    remote_url: String,
    db_dir: String,
    wissen: Option<Result<analyse::Wissen, String>>, // None = noch nicht geladen
    explain: bool,                                    // Erklär-Hinweise hinter den Zeilen
    clippy: bool,
    has_clippy: Option<bool>,
    sel_lines: (usize, usize), // markierte Zeilen im Editor (ab 0)
    creating: Option<(String, String)>, // neue Datei: (Ordner, getippter Name)
    watch_alive: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>, // Ordner-Wächter des geöffneten Ordners
    fix_req: Option<usize>,                                             // "Beheben" im Code geklickt: Index in problems
    complete_sel: usize,                                                // Autovervollständigung: gewählte Zeile
    complete_open: bool,                                                // Liste war im letzten Bild offen
    complete_skip: Option<usize>,                                       // mit Esc zugemacht an dieser Stelle
    complete_rows: Vec<(Rect, (String, bool))>,                               // Vorschläge im letzten Bild: wo, welcher Name
    create_focus: bool,
    files: Vec<File>,
    open_dirs: HashSet<String>,
    tabs: Vec<usize>,
    active: Option<usize>, // Index in `files`
    view: View,
    sidebar: bool,
    panel: bool,
    panel_tab: PanelTab,
    minimap: bool,
    font_size: f32,
    cursor: (usize, usize),
    jump_to: Option<usize>,
    scroll_to: Option<f32>,
    search: String,
    match_case: bool,
    changes: Vec<Change>,
    problems: Vec<Problem>,
    commit_msg: String,
    ext_filter: String,
    output: Vec<String>,
    term_lines: Vec<String>,
    term_input: String,
    term_focus: bool,
    palette: Option<String>,
    palette_sel: usize,
    palette_fresh: bool,
    toast: Option<(String, f64)>,
    rename: Option<(usize, String)>, // Datei + neuer Name, der gerade getippt wird
    rename_focus: bool,
    confirm_delete: Option<usize>,
    find: Option<String>,
    find_focus: bool,
    find_opts: [bool; 3],
    root: Option<PathBuf>, // geöffneter Ordner
    git_ok: bool,          // root liegt in einem Git-Repo
    laedt: bool,           // der Ordner wird noch gelesen
    git_laeuft: bool,
    git_nochmal: bool, // während `git status` lief, hat sich wieder was geändert
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    wake: backend::Wake,
    term_pid: Option<u32>, // läuft gerade ein Befehl im Terminal?
    term_stdin: Option<std::process::ChildStdin>, // Eingang des laufenden Befehls
    term_offen: [String; 2], // angefangene letzte Zeile je Ausgabe (stdout, stderr), z. B. eine Frage von `input()`
    term_cwd: Option<PathBuf>,
    checking: bool,
    check_dir: PathBuf, // Ordner mit der Cargo.toml, in dem der laufende Check läuft
    check_texte: HashMap<String, String>, // Dateien, wie der laufende Check sie sieht
    geprueft: HashMap<String, String>,    // Dateien, zu denen die angezeigten Probleme gehören: nur darauf passen ihre Spalten
    rueckweg: Vec<Rueckweg>,
    folge: Option<Folge>,
    format_beim_speichern: bool,
    #[cfg(neu)]
    umbenennen: Option<Umbenennen>,
    check_again: bool,
    find_hits: Vec<Range<usize>>, // Byte-Bereiche in der aktiven Datei
    find_cur: usize,
    find_err: bool,
    find_last: (String, [bool; 3]),
    select_to: Option<Range<usize>>, // Treffer, der im Editor markiert werden soll
    quit_dialog: Option<Action>, // fragt nach ungespeicherten Dateien, danach kommt diese Aktion
    quitting: bool,
    update: update::Update,
    update_beim_start: bool,
    update_setup: Option<PathBuf>, // geprüfter Installer: startet, sobald Syntax zugeht
}

impl Default for App {
    fn default() -> Self {
        let (tx, rx) = channel();
        Self {
            laden: plugins::Laden::default(),
            theme: Theme::build(&THEMES[0]),
            theme_name: THEMES[0].0.to_owned(),
            keys: default_keys(),
            recording: None,
            settings: false,
            settings_tab: STab::Look,
            code_font: CODE_FONTS[0].0.into(),
            ui_font: UI_FONTS[0].0.into(),
            git_name: String::new(),
            git_email: String::new(),
            remote_url: String::new(),
            db_dir: db_default(),
            wissen: None,
            explain: true,
            clippy: false,
            has_clippy: None,
            sel_lines: (0, 0),
            creating: None,
            watch_alive: None,
            fix_req: None,
            complete_sel: 0,
            complete_open: false,
            complete_skip: None,
            complete_rows: Vec::new(),
            create_focus: false,
            files: Vec::new(),
            open_dirs: HashSet::new(),
            tabs: Vec::new(),
            active: None,
            view: View::Explorer,
            sidebar: true,
            panel: false,
            panel_tab: PanelTab::Terminal,
            minimap: true,
            font_size: 14.0,
            cursor: (1, 1),
            jump_to: None,
            scroll_to: None,
            search: String::new(),
            match_case: false,
            changes: Vec::new(),
            problems: Vec::new(),
            commit_msg: String::new(),
            ext_filter: String::new(),
            output: Vec::new(),
            term_lines: Vec::new(),
            term_input: String::new(),
            term_focus: false,
            palette: None,
            palette_sel: 0,
            palette_fresh: false,
            toast: None,
            rename: None,
            rename_focus: false,
            confirm_delete: None,
            find: None,
            find_focus: false,
            find_opts: [false; 3],
            root: None,
            git_ok: false,
            laedt: false,
            git_laeuft: false,
            git_nochmal: false,
            tx,
            rx,
            wake: std::sync::Arc::new(|| {}),
            term_pid: None,
            term_stdin: None,
            term_offen: Default::default(),
            term_cwd: None,
            checking: false,
            check_dir: PathBuf::new(),
            check_texte: HashMap::new(),
            geprueft: HashMap::new(),
            rueckweg: Vec::new(),
            folge: None,
            format_beim_speichern: false,
            #[cfg(neu)]
            umbenennen: None,
            check_again: false,
            find_hits: Vec::new(),
            find_cur: 0,
            find_err: false,
            find_last: (String::new(), [false; 3]),
            select_to: None,
            quit_dialog: None,
            quitting: false,
            update: update::Update::default(),
            update_beim_start: true,
            update_setup: None,
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, root: &mut Ui, _: &mut eframe::Frame) {
        let ctx = &root.ctx().clone();
        window_resize_edges(ctx);
        self.poll(ctx);
        self.update_weiter(ctx);
        self.handle_close(ctx);
        let mut act = self.shortcuts(ctx);
        // Vor dem Editor, damit Pfeiltasten/Enter in der Palette landen
        self.palette(ctx, &mut act);
        self.title_bar(root, ctx, &mut act);
        self.status_bar(root, &mut act);
        self.activity_bar(root, &mut act);
        if self.sidebar {
            self.side_bar(root, &mut act);
        }
        if self.panel {
            self.bottom_panel(root, ctx, &mut act);
        }
        self.editor_area(root, &mut act);
        if let Some(i) = self.fix_req.take() {
            act = Some(Action::FixProblem(i));
        }
        if let Some(a) = act {
            self.run_action(ctx, a);
            ctx.request_repaint();
        }
        self.delete_dialog(ctx);
        self.quit_dialog_ui(ctx);
        #[cfg(neu)]
        self.umbenennen_dialog(ctx);
        self.show_toast(ctx);
    }
}

//  Aktionen 

impl App {
    /// Zentrale Stelle für alle Aktionen – hier kommt deine echte Logik rein.
    fn run_action(&mut self, ctx: &egui::Context, a: Action) {
        match a {
            Action::NewFile => self.new_file_in(""),
            Action::Duplicate(i) => {
                let path = self.free_path(&self.files[i].path);
                let text = self.files[i].text.clone();
                self.files.push(File::new(&path, &text));
                self.open(self.files.len() - 1);
            }
            Action::StartRename(i) => self.start_rename(i),
            Action::AskDelete(i) => self.confirm_delete = Some(i),
            // ungespeicherte Dateien: erst fragen, danach geht es mit derselben Aktion weiter
            Action::OpenFolder | Action::CloseFolder if self.files.iter().any(File::dirty) => self.quit_dialog = Some(a),
            Action::OpenFolder => self.pick_folder(ctx),
            Action::CloseFolder => self.close_folder(ctx),
            Action::Save => {
                if let Some(i) = self.active {
                    self.formatieren(ctx, i);
                    if self.save_file(ctx, i) {
                        self.after_save();
                    }
                }
            }
            Action::CloseTab => {
                if let Some(i) = self.active {
                    self.close(i);
                }
            }
            #[cfg(neu)]
            Action::RenameSymbol => self.namen_umbenennen(ctx),
            // die offene Datei gehört einem Sprach-Plugin: sie selbst starten
            Action::Run if self.active_plugin().is_some() => {
                if self.save_all(ctx) {
                    let (Some(s), Some(i), Some(root)) = (self.active_plugin(), self.active, self.root.clone()) else { return };
                    match plugins::start(&s, &root, &root.join(&self.files[i].path)) {
                        Some(befehl) => {
                            self.panel = true;
                            self.panel_tab = PanelTab::Terminal;
                            self.term_focus = true;
                            self.run_terminal(&befehl);
                        }
                        None => self.notify(ctx, tr("Diese Sprache kann Syntax noch nicht starten")),
                    }
                }
            }
            Action::Run if self.active.is_some_and(|i| self.laden.fehlt(self.files[i].name()).is_some()) => {
                self.notify(ctx, tr("Dafür gibt es ein Plugin, unten in der Leiste laden"));
            }
            Action::Run | Action::Test => match self.cargo_dir() {
                None => self.notify(ctx, "Im geöffneten Ordner ist kein Cargo-Projekt"),
                Some(dir) if self.save_all(ctx) => {
                    self.panel = true;
                    self.panel_tab = PanelTab::Terminal;
                    // --manifest-path: läuft auch, wenn der Desktop statt des Projektordners offen ist
                    let was = if a == Action::Test { "test" } else { "run" };
                    self.run_terminal(&format!("cargo {was} --manifest-path \"{}\"", dir.join("Cargo.toml").display()));
                }
                Some(_) => {}
            },
            Action::ToggleSidebar => self.sidebar ^= true,
            Action::TogglePanel => self.panel ^= true,
            Action::ToggleMinimap => self.minimap ^= true,
            Action::ToggleTheme => {
                let name = if self.theme.dark { "Syntax Hell" } else { "Syntax Dunkel" };
                self.set_theme(ctx, name);
                self.save_settings();
            }
            Action::OpenSettings => {
                self.settings = true;
                self.load_git_identity();
            }
            Action::FixProblem(i) => {
                let fixes = self.problems.get(i).map(|p| p.fixes.iter().take(1).cloned().collect()).unwrap_or_default();
                let bekannt = self.problems.iter().filter(|p| p.is_error).map(|p| self.stelle(p)).collect();
                self.folge = Some(Folge { runden: 5, bekannt: Some(bekannt) });
                self.apply_fixes(ctx, fixes);
            }
            Action::FixAll => {
                // sichere zuerst; unsichere werden zurückgenommen, wenn danach mehr Fehler da sind
                let fixes: Vec<_> = self.problems.iter().filter_map(|p| p.fixes.iter().find(|f| f.sure).or(p.fixes.first()).cloned()).collect();
                if fixes.is_empty() {
                    self.notify(ctx, tr("Nichts, was Syntax selbst beheben kann"));
                }
                self.folge = Some(Folge { runden: 5, bekannt: None });
                self.apply_fixes(ctx, fixes);
            }
            Action::ToggleExplain => {
                self.explain ^= true;
                self.save_settings();
            }
            Action::GitPush | Action::GitPull => match (&self.root, self.git_ok) {
                (Some(root), true) => {
                    let cmd = if a == Action::GitPush { "push -u origin HEAD" } else { "pull" };
                    let line = format!("git -C \"{}\" {cmd}", root.display());
                    self.panel = true;
                    self.panel_tab = PanelTab::Terminal;
                    self.run_terminal(&line);
                }
                _ => self.notify(ctx, tr("Der Ordner ist kein Git-Repository")),
            },
            Action::ShowView(v) => {
                self.view = v;
                self.sidebar = true;
                if v == View::Extensions {
                    self.laden.suchen(false, self.wake.clone());
                }
                if v == View::Git {
                    self.refresh_git();
                }
            }
            Action::ShowTerminal => {
                self.panel = true;
                self.panel_tab = PanelTab::Terminal;
                self.term_focus = true;
            }
            Action::QuickOpen => self.open_palette(""),
            Action::Commands => self.open_palette(">"),
            Action::FontBigger => self.font_size = (self.font_size + 1.0).min(32.0),
            Action::FontSmaller => self.font_size = (self.font_size - 1.0).max(8.0),
            Action::OpenFile(i, line) => {
                self.settings = false;
                self.open(i);
                self.jump_to = line;
            }
            Action::Find if self.active.is_some() => {
                self.find.get_or_insert_with(String::new);
                self.find_focus = true;
            }
            Action::Find => {} // ohne offene Datei gibt's nichts zu suchen
            Action::CheckUpdate => self.update.suchen(false, self.wake.clone()),
            Action::InstallUpdate => {
                if let update::Stand::Da(neu) = self.update.stand() {
                    self.update.laden(neu, self.wake.clone());
                }
            }
            Action::Quit => ctx.send_viewport_cmd(ViewportCommand::Close),
        }
    }

    /// Installiertes Sprach-Plugin der offenen Datei
    fn active_plugin(&self) -> Option<std::sync::Arc<plugins::Sprache>> {
        plugins::fuer(self.files[self.active?].name())
    }

    fn plugin_holen(&self, a: plugins::Angebot) {
        if let Some(dir) = plugin_ordner() {
            self.laden.holen(a, dir, self.tx.clone(), self.wake.clone());
        }
    }

    /// Lässt das Sprach-Plugin die gespeicherte Fassung einer Datei prüfen.
    fn plugin_pruefen(&self, i: usize) {
        let f = &self.files[i];
        plugins::pruefen(f.name(), f.path.clone(), f.saved.clone(), self.tx.clone(), self.wake.clone());
    }

    /// Ausgabe des Terminals: ganze Zeilen kommen in die Liste, der Rest bleibt offen.
    fn term_text(&mut self, q: usize, text: &str) {
        self.term_offen[q] += text;
        while let Some(k) = self.term_offen[q].find('\n') {
            let zeile: String = self.term_offen[q].drain(..=k).collect();
            self.term_lines.push(zeile.trim_end_matches(['\r', '\n']).to_owned());
        }
    }

    /// Schickt eine Zeile an das laufende Programm; steht noch eine Frage offen, kommt die Antwort dahinter.
    fn term_eingabe(&mut self, zeile: &str) {
        use std::io::Write;
        let frage = std::mem::take(&mut self.term_offen).concat();
        self.term_lines.push(format!("{frage}{zeile}"));
        if let Some(s) = &mut self.term_stdin {
            let _ = s.write_all(format!("{zeile}\n").as_bytes()); // Programm schon zu Ende: dann liest es keiner mehr
        }
    }

    /// Terminal-Eingabe: läuft in cmd.exe im Ordner des Terminals, `cd` merkt sich Syntax selbst.
    fn run_terminal(&mut self, cmd: &str) {
        let cmd = cmd.trim();
        if cmd == "clear" || cmd == "cls" {
            self.term_lines.clear();
            return;
        }
        self.term_lines.push(format!("$ {cmd}"));
        if cmd.is_empty() {
            return;
        }
        let cwd = self.term_cwd.clone().or_else(|| std::env::current_dir().ok()).unwrap_or_default();
        if cmd == "cd" || cmd.starts_with("cd ") {
            let dir = cmd[2..].trim().trim_start_matches("/d ").trim().trim_matches('"');
            if dir.is_empty() {
                self.term_lines.push(cwd.display().to_string());
            } else {
                // absolute() statt canonicalize(): cmd.exe mag keine \\?\-Pfade
                match std::path::absolute(cwd.join(dir)) {
                    Ok(p) if p.is_dir() => self.term_cwd = Some(p),
                    _ => self.term_lines.push(uebersetzt(&format!("Ordner nicht gefunden: {dir}"))),
                }
            }
            return;
        }
        if self.term_pid.is_some() {
            self.term_lines.push(tr("Es läuft noch ein Befehl. Erst oben rechts abbrechen.").into());
            return;
        }
        match backend::spawn_shell(cmd, &cwd, self.tx.clone(), self.wake.clone()) {
            Ok((pid, eingang)) => (self.term_pid, self.term_stdin) = (Some(pid), eingang),
            Err(e) => self.term_lines.push(uebersetzt(&format!("Konnte nicht starten: {e}"))),
        }
    }

    /// Holt ab, was Terminal und cargo check im Hintergrund geschickt haben.
    fn poll(&mut self, ctx: &egui::Context) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Text(q, text) => self.term_text(q, &text),
                Msg::Done(code) => {
                    self.term_pid = None;
                    self.term_stdin = None;
                    self.term_lines.extend(std::mem::take(&mut self.term_offen).into_iter().filter(|z| !z.is_empty()));
                    self.refresh_git(); // nach push/pull/commit im Terminal
                    self.term_lines.push(match code {
                        Some(0) => tr("Fertig").into(),
                        Some(c) => format!("{} {c}", tr("Beendet mit Code")),
                        None => tr("Abgebrochen").into(),
                    });
                }
                Msg::Changed(list) => {
                    let mut real = false;
                    for (path, text, crlf) in list {
                        match self.files.iter_mut().find(|f| f.path == path) {
                            Some(f) if f.saved == text => f.on_disk = true, // eigenes Speichern oder nichts Neues
                            Some(f) if f.text == f.saved => {
                                f.text = text.clone();
                                f.saved = text;
                                f.crlf = crlf;
                                f.on_disk = true;
                                real = true;
                            }
                            Some(f) => {
                                // Hier ungespeicherte Änderungen: nicht überschreiben, nur Bescheid sagen
                                f.on_disk = true;
                                let msg = format!("{}: {}", f.name(), tr("wurde außerhalb geändert, deine Änderungen sind noch nicht gespeichert"));
                                self.notify(ctx, &msg);
                            }
                            None => {
                                self.files.push(File { saved: text.clone(), path, text, crlf, on_disk: true });
                                real = true;
                            }
                        }
                    }
                    if real {
                        for &i in &self.tabs {
                            self.plugin_pruefen(i);
                        }
                        self.refresh_git();
                        self.start_check();
                    }
                }
                #[cfg(neu)]
                Msg::Gone(list) => {
                    for path in list {
                        let Some(i) = self.files.iter().position(|f| f.path == path && f.on_disk) else { continue };
                        if self.files[i].dirty() {
                            // ungespeicherte Arbeit nicht wegwerfen: bleibt offen, Speichern legt sie neu an
                            self.files[i].on_disk = false;
                            let msg = format!("{}: {}", self.files[i].name(), tr("wurde außerhalb gelöscht, deine Änderungen sind noch offen"));
                            self.notify(ctx, &msg);
                        } else {
                            self.forget_file(i);
                        }
                    }
                    self.refresh_git();
                    self.start_check();
                }
                Msg::Loaded(liste) => self.geladen(ctx, liste),
                Msg::Git(status) => {
                    self.git_laeuft = false;
                    self.git_ok = status.is_some();
                    self.changes = status.unwrap_or_default().into_iter().map(|(path, kind, staged)| Change { path, kind, staged }).collect();
                    self.changes.sort_by(|a, b| a.path.cmp(&b.path)); // der Dateibaum sucht darin
                    if std::mem::take(&mut self.git_nochmal) {
                        self.refresh_git();
                    }
                }
                Msg::PluginDa => {
                    for &i in &self.tabs {
                        self.plugin_pruefen(i);
                    }
                }
                Msg::Plugin(path, text, probleme) => {
                    // inzwischen anders gespeichert, umbenannt oder Plugin entfernt: das Ergebnis passt nicht mehr
                    if self.files.iter().any(|f| f.path == path && f.saved == text && plugins::fuer(f.name()).is_some()) {
                        self.problems.retain(|p| p.path != path);
                        self.problems.extend(probleme);
                    }
                }
                Msg::Check(mut problems, out) => {
                    // Pfade kommen relativ zur Cargo.toml, die Dateien hier relativ zum geöffneten Ordner
                    let root = self.root.clone().unwrap_or_default();
                    let neu = |p: &str| relativ(&self.check_dir, &root, p);
                    for p in &mut problems {
                        p.path = neu(&p.path);
                        for e in p.fixes.iter_mut().flat_map(|f| f.edits.iter_mut()) {
                            e.path = neu(&e.path);
                        }
                    }
                    self.ensure_wissen();
                    if let (Some(Ok(w)), false) = (&self.wissen, english()) {
                        // deutsche Erklärung aus dem Rust-Wissen-Vault als letzter Hinweis
                        for p in &mut problems {
                            if let Some((_, erkl)) = p.code.as_deref().and_then(|c| w.fehlercode(c)) {
                                p.help.push(format!("{}: {erkl}", p.code.as_deref().unwrap_or_default()));
                            }
                        }
                    }
                    problems.extend(self.problems.drain(..).filter(|p| plugins::fuer(&p.path).is_some())); // die kennt cargo nicht
                    self.problems = problems;
                    self.output = out;
                    self.checking = false;
                    self.geprueft = std::mem::take(&mut self.check_texte);
                    self.korrekturen_pruefen(ctx);
                    if std::mem::take(&mut self.check_again) {
                        self.start_check();
                    }
                }
            }
        }
        // shortcut: das Terminal hält nur die letzten 5000 Zeilen, reicht für Build-Ausgaben
        if self.term_lines.len() > 5000 {
            self.term_lines.drain(..self.term_lines.len() - 5000);
        }
    }

    fn pick_folder(&mut self, ctx: &egui::Context) {
        if let Some(dir) = rfd::FileDialog::new().set_title(tr("Ordner öffnen")).pick_folder() {
            self.open_folder(ctx, dir);
        }
    }

    fn open_folder(&mut self, ctx: &egui::Context, dir: PathBuf) {
        if !dir.is_dir() {
            self.notify(ctx, &format!("Ordner nicht gefunden: {}", dir.display()));
            return;
        }
        self.projekt_leeren();
        let name = dir.file_name().map_or_else(|| dir.display().to_string(), |n| n.to_string_lossy().into_owned());
        ctx.send_viewport_cmd(ViewportCommand::Title(format!("{name} – {APP_NAME}")));
        self.term_cwd = Some(dir.clone());
        self.root = Some(dir.clone());
        self.laedt = true;
        backend::laden_starten(dir, self.tx.clone(), self.wake.clone());
        self.refresh_git();
    }

    /// Der Ordner ist gelesen. Was inzwischen hier angelegt wurde, bleibt.
    fn geladen(&mut self, ctx: &egui::Context, liste: Vec<(String, String, bool)>) {
        self.laedt = false;
        let da: HashSet<String> = self.files.iter().map(|f| f.path.clone()).collect();
        self.files.extend(liste.into_iter().filter(|(p, _, _)| !da.contains(p)).map(|(path, text, crlf)| File { saved: text.clone(), path, text, crlf, on_disk: true }));
        self.start_watch();
        self.start_check();
        let name = self.root.as_deref().and_then(Path::file_name).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        self.notify(ctx, &format!("{name}: {} {}", self.files.len(), tr("Dateien geladen")));
    }

    /// Schließt das Projekt; Syntax bleibt offen und ist wieder leer.
    fn close_folder(&mut self, ctx: &egui::Context) {
        self.projekt_leeren();
        ctx.send_viewport_cmd(ViewportCommand::Title(APP_NAME.to_owned()));
    }

    /// Alles vergessen, was zum offenen Projekt gehört.
    fn projekt_leeren(&mut self) {
        if let Some(alive) = self.watch_alive.take() {
            alive.store(false, std::sync::atomic::Ordering::Relaxed);
        }
        if let Some(pid) = self.term_pid.take() {
            backend::kill_tree(pid); // z. B. cargo run vom alten Projekt
        }
        // Neuer Kanal: was Wächter und cargo vom alten Projekt noch schicken, kommt nicht mehr an
        (self.tx, self.rx) = channel();
        self.checking = false;
        self.check_again = false;
        self.check_texte.clear();
        self.geprueft.clear();
        self.rueckweg.clear();
        self.folge = None;
        #[cfg(neu)]
        {
            self.umbenennen = None;
        }
        self.root = None;
        self.term_cwd = None;
        self.git_ok = false;
        self.laedt = false;
        self.git_laeuft = false;
        self.git_nochmal = false;
        self.files.clear();
        self.tabs.clear();
        self.active = None;
        self.open_dirs.clear();
        self.creating = None;
        self.rename = None;
        self.confirm_delete = None;
        self.fix_req = None;
        self.jump_to = None;
        self.select_to = None;
        self.find = None;
        self.find_hits.clear();
        self.changes.clear();
        self.commit_msg.clear();
        self.problems.clear();
        self.output.clear();
        self.term_lines.clear();
        self.term_stdin = None;
        self.term_offen = Default::default();
    }

    /// Schreibt eine Datei auf die Platte. Ohne geöffneten Ordner wird erst einer gewählt.
    fn save_file(&mut self, ctx: &egui::Context, i: usize) -> bool {
        if self.root.is_none() {
            let Some(dir) = rfd::FileDialog::new().set_title(tr("Ordner zum Speichern wählen")).pick_folder() else {
                return false;
            };
            self.term_cwd.get_or_insert(dir.clone());
            self.root = Some(dir);
            self.start_watch();
        }
        let root = self.root.clone().unwrap_or_default();
        let f = &self.files[i];
        // Für Syntax neu: nicht über eine Datei schreiben, die dort schon liegt
        if !f.on_disk {
            if let Err(e) = backend::anlegen(&root, &f.path) {
                let msg = if e.kind() == std::io::ErrorKind::AlreadyExists {
                    format!("{}: {}", f.path, tr("gibt es im Ordner schon, erst umbenennen"))
                } else {
                    format!("{} {}: {}", f.name(), tr("konnte nicht gespeichert werden"), tr(&e.to_string()))
                };
                self.notify(ctx, &msg);
                return false;
            }
        }
        match backend::save(&root, &f.path, &f.text, f.crlf) {
            Ok(()) => {
                let f = &mut self.files[i];
                f.saved = f.text.clone();
                f.on_disk = true;
                self.plugin_pruefen(i);
                true
            }
            Err(e) => {
                let msg = format!("{} {}: {}", self.files[i].name(), tr("konnte nicht gespeichert werden"), tr(&e.to_string()));
                self.notify(ctx, &msg);
                false
            }
        }
    }

    /// Formatiert eine Rust-Datei wie `cargo fmt`, wenn das eingeschaltet ist. Mit Syntaxfehlern bleibt sie, wie sie ist.
    fn formatieren(&mut self, ctx: &egui::Context, i: usize) {
        let f = &self.files[i];
        if !self.format_beim_speichern || !f.path.ends_with(".rs") {
            return;
        }
        let pfad = self.root.clone().unwrap_or_default().join(&f.path);
        match backend::formatieren(&pfad, &f.text) {
            Ok(Some(neu)) if neu != f.text => {
                // Cursor bleibt beim selben Zeichen, auch wenn sich Leerzeichen und Umbrüche ändern
                let id = Id::unique(("code", &f.path));
                if let Some(c) = egui::text_edit::TextEditState::load(ctx, id).and_then(|st| st.cursor.char_range()) {
                    set_cursor(ctx, id, gleiche_stelle(&f.text, &neu, c.primary.index.0));
                }
                self.files[i].text = neu;
            }
            Ok(_) => {}
            Err(e) => self.notify(ctx, &format!("{}: {e}", tr("rustfmt konnte nicht gestartet werden"))),
        }
    }

    /// Speichert alle geänderten Dateien; false, wenn eine nicht ging.
    fn save_all(&mut self, ctx: &egui::Context) -> bool {
        let dirty: Vec<usize> = (0..self.files.len()).filter(|&i| self.files[i].dirty()).collect();
        let mut ok = true;
        for i in dirty {
            self.formatieren(ctx, i);
            ok &= self.save_file(ctx, i);
            if self.root.is_none() {
                return false; // Ordnerwahl abgebrochen
            }
        }
        self.after_save();
        ok
    }

    /// Beobachtet den geöffneten Ordner; ein älterer Wächter hört auf.
    fn start_watch(&mut self) {
        if let Some(old) = self.watch_alive.take() {
            old.store(false, std::sync::atomic::Ordering::Relaxed);
        }
        let Some(root) = self.root.clone() else { return };
        let alive = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
        backend::watch(root, alive.clone(), self.tx.clone(), self.wake.clone());
        self.watch_alive = Some(alive);
    }

    /// Setzt Korrekturen von rustc/clippy in die Dateien ein und speichert sie.
    fn apply_fixes(&mut self, ctx: &egui::Context, mut fixes: Vec<backend::Fix>) {
        backend::doppelte_fixes_weg(&mut fixes);
        let stufe = backend::fruehste_stufe(&self.problems);
        // "convert the identifier to snake case" usw.: eine Stelle, ein Name
        let is_rename = |f: &backend::Fix| f.label.starts_with("convert the identifier to") && f.edits.len() == 1 && f.edits[0].line == f.edits[0].end_line;
        let renames: Vec<backend::Edit> = fixes.iter().filter(|f| is_rename(f)).flat_map(|f| f.edits.clone()).collect();
        // rustc schlägt nur die Definition vor: der Name muss überall mit, auch in anderen Dateien
        #[cfg(neu)]
        let (edits, verbunden) = {
            let mut edits: Vec<backend::Edit> = fixes.into_iter().filter(|f| !is_rename(f)).flat_map(|f| f.edits).collect();
            let mut verbunden: HashSet<String> = HashSet::new();
            for e in &renames {
                let Some(f) = self.files.iter().find(|f| f.path == e.path) else { continue };
                let byte = f.text.split_inclusive('\n').take(e.line).map(str::len).sum::<usize>() + f.text.lines().nth(e.line).map_or(0, |l| l.chars().take(e.col).map(char::len_utf8).sum());
                match self.umbenennen_plan(&e.path, byte, &e.text) {
                    Ok(plan) => {
                        verbunden.extend(plan.edits.iter().map(|e| e.path.clone()));
                        edits.extend(plan.edits);
                    }
                    Err(grund) => self.notify(ctx, tr(grund)),
                }
            }
            // eine der Dateien ist nicht bereit: dann keine, sonst wäre der Name nur halb geändert
            let bereit = |p: &String| self.files.iter().any(|f| f.path == *p && !f.dirty() && self.geprueft.get(p) == Some(&f.text));
            if !verbunden.iter().all(bereit) {
                self.notify(ctx, tr("wird gerade neu geprüft, gleich nochmal versuchen"));
                return;
            }
            (edits, verbunden)
        };
        #[cfg(not(neu))]
        let (edits, verbunden) = (fixes.into_iter().flat_map(|f| f.edits).collect::<Vec<backend::Edit>>(), HashSet::<String>::new());
        let mut gruppe = Vec::new();
        let mut paths: Vec<&str> = edits.iter().map(|e| e.path.as_str()).collect();
        paths.sort_unstable();
        paths.dedup();
        let mut done = 0;
        for path in paths {
            let Some(i) = self.files.iter().position(|f| f.path == path) else { continue };
            if self.files[i].text != self.files[i].saved {
                // Die Stellen gelten für die gespeicherte Fassung
                let msg = format!("{}: {}", self.files[i].name(), tr("erst speichern, dann beheben"));
                self.notify(ctx, &msg);
                continue;
            }
            if self.geprueft.get(path) != Some(&self.files[i].text) {
                // Datei hat sich seit der Prüfung geändert (z. B. gerade schon behoben): die Spalten passen nicht mehr
                let msg = format!("{}: {}", self.files[i].name(), tr("wird gerade neu geprüft, gleich nochmal versuchen"));
                self.notify(ctx, &msg);
                continue;
            }
            let mine: Vec<&backend::Edit> = edits.iter().filter(|e| e.path == path && (cfg!(neu) || !renames.contains(e))).collect();
            #[allow(unused_mut)]
            let mut new = backend::apply_edits(&self.files[i].text, &mine);
            // Umbenennen: rustc schlägt nur die Definition vor, wir ändern den Namen überall in der Datei
            #[cfg(not(neu))]
            for e in renames.iter().filter(|e| e.path == path) {
                let old = self.files[i].text.lines().nth(e.line).map(|l| l.chars().skip(e.col).take(e.end_col - e.col).collect::<String>());
                if let Some(old) = old.filter(|o| !o.is_empty()) {
                    new = rename_word(&new, &old, &e.text);
                }
            }
            if new != self.files[i].text {
                let alt = std::mem::replace(&mut self.files[i].text, new.clone());
                if self.save_file(ctx, i) {
                    done += 1;
                    if verbunden.contains(path) {
                        gruppe.push((path.to_owned(), alt, new));
                    } else {
                        let vorher = self.problems.iter().filter(|p| p.path == path && backend::zaehlt(p, stufe)).count();
                        self.rueckweg.push(Rueckweg { dateien: vec![(path.to_owned(), alt, new)], vorher, stufe, ganz: false });
                    }
                    // alte Stellen gelten nicht mehr: Knöpfe weg, bis der neue Check da ist
                    self.geprueft.remove(path);
                    for p in self.problems.iter_mut().filter(|p| p.path == path) {
                        p.fixes.clear();
                    }
                }
            }
        }
        if !gruppe.is_empty() {
            self.rueckweg.push(Rueckweg { dateien: gruppe, vorher: self.problems.iter().filter(|p| backend::zaehlt(p, stufe)).count(), stufe, ganz: true });
        }
        if done > 0 {
            self.after_save();
            self.notify(ctx, &format!("{} {done} {}", tr("Behoben in"), tr(if done == 1 { "Datei" } else { "Dateien" })));
        }
    }

    /// Nach einem Check: Korrekturen, die neue Fehler gemacht haben, wieder zurücknehmen.
    fn korrekturen_pruefen(&mut self, ctx: &egui::Context) {
        let mut zurueck = 0;
        for r in std::mem::take(&mut self.rueckweg) {
            if r.dateien.iter().any(|(path, _, neu)| self.geprueft.get(path) != Some(neu)) {
                // dieser Check lief noch auf dem alten Text; ist die Datei inzwischen anders gespeichert, kommt keiner mehr
                if r.dateien.iter().all(|(path, _, neu)| self.files.iter().any(|f| f.path == *path && f.saved == *neu)) {
                    self.rueckweg.push(r);
                } else {
                    self.folge = None;
                }
                continue;
            }
            let jetzt = self.problems.iter().filter(|p| backend::zaehlt(p, r.stufe) && (r.ganz || p.path == r.dateien[0].0)).count();
            let text = |p: &str| self.files.iter().find(|f| f.path == p).map_or("", |f| f.text.as_str());
            // eine Gruppe ganz oder gar nicht: sonst hieße der Name in jeder Datei anders
            if !r.dateien.iter().all(|(path, _, neu)| zuruecknehmen(r.vorher, jetzt, text(path), neu)) {
                continue;
            }
            for (path, alt, _) in r.dateien {
                let Some(i) = self.files.iter().position(|f| f.path == path) else { continue };
                self.files[i].text = alt;
                if self.save_file(ctx, i) {
                    zurueck += 1;
                }
            }
        }
        if zurueck > 0 {
            self.folge = None;
            self.notify(ctx, tr("Zurückgenommen: es hätte neue Fehler gemacht"));
            self.after_save();
        } else if self.rueckweg.is_empty() {
            self.folge_beheben(ctx);
        }
    }

    /// Fehler wiedererkennen, auch wenn sich die Zeilennummern verschoben haben
    fn stelle(&self, p: &Problem) -> (String, String) {
        let zeile = self.files.iter().find(|f| f.path == p.path).and_then(|f| f.saved.lines().nth(p.line));
        (p.path.clone(), zeile.unwrap_or_default().trim().to_owned())
    }

    /// Nächste Runde nach "Beheben": z. B. steht in der Funktion jetzt `&mut`, also brauchen es auch die Aufrufe
    fn folge_beheben(&mut self, ctx: &egui::Context) {
        let Some(Folge { runden, bekannt }) = self.folge.take() else { return };
        let fixes: Vec<_> = self
            .problems
            .iter()
            .filter(|p| p.is_error)
            .filter_map(|p| match &bekannt {
                None => p.fixes.iter().find(|f| f.sure),
                Some(b) => backend::folge_fix(p).filter(|_| !b.contains(&self.stelle(p))),
            })
            .cloned()
            .collect();
        // inzwischen weitergetippt: nicht dazwischenfunken
        let bereit = |e: &backend::Edit| self.files.iter().any(|f| f.path == e.path && !f.dirty() && self.geprueft.get(&f.path) == Some(&f.text));
        if runden > 0 && !fixes.is_empty() && fixes.iter().flat_map(|f| &f.edits).all(bereit) {
            self.folge = Some(Folge { runden: runden - 1, bekannt });
            self.apply_fixes(ctx, fixes);
        }
    }

    /// Was sich ändert, wenn der Name bei `byte` überall `neu` heißt. Err: der Grund, warum es nicht sicher geht.
    #[cfg(neu)]
    fn umbenennen_plan(&self, pfad: &str, byte: usize, neu: &str) -> Result<neu::verstehen::Plan, &'static str> {
        let root = self.root.clone().unwrap_or_default();
        // nächste Cargo.toml über der Datei: nur dieses Paket prüft cargo danach
        let paket = |p: &str| root.join(p).ancestors().skip(1).find(|d| d.join("Cargo.toml").is_file()).map(Path::to_path_buf);
        let meins = paket(pfad);
        let (texte, andere): (Vec<&File>, Vec<&File>) = self.files.iter().filter(|f| f.path.ends_with(".rs")).partition(|f| paket(&f.path) == meins);
        let texte: Vec<(String, String)> = texte.into_iter().map(|f| (f.path.clone(), f.text.clone())).collect();
        let wissen = self.wissen.as_ref().and_then(|w| w.as_ref().ok());
        let plan = neu::umbenennen(wissen, &texte, pfad, byte, neu)?;
        if plan.lokal {
            return Ok(plan);
        }
        let Some(meins) = meins else { return Err("Ohne Cargo-Projekt kann Syntax nicht prüfen, ob das Umbenennen stimmt") };
        // shortcut: über mehrere Pakete eines Workspace hinweg wird nicht umbenannt, cargo check läuft nur im eigenen
        let workspace = meins.ancestors().any(|d| std::fs::read_to_string(d.join("Cargo.toml")).is_ok_and(|t| t.contains("[workspace")));
        if workspace && andere.iter().any(|f| f.text.split(|z: char| !z.is_alphanumeric() && z != '_').any(|w| w == plan.alt)) {
            return Err("Der Name steht auch in anderen Paketen dieses Workspace");
        }
        Ok(plan)
    }

    /// F2: Dialog für den Namen unter dem Cursor öffnen
    #[cfg(neu)]
    fn namen_umbenennen(&mut self, ctx: &egui::Context) {
        let Some(f) = self.active.map(|i| &self.files[i]).filter(|f| f.path.ends_with(".rs")) else { return };
        let c = egui::text_edit::TextEditState::load(ctx, Id::unique(("code", &f.path))).and_then(|st| st.cursor.char_range()).map(|r| r.primary.index.0);
        match c.and_then(|c| neu::wort_bei(&f.text, c)) {
            Some((byte, alt)) => self.umbenennen = Some(Umbenennen { datei: f.path.clone(), byte, neu: alt.clone(), alt, fehler: None, frisch: true }),
            None => self.notify(ctx, tr("Setz den Cursor auf einen Namen")),
        }
    }

    #[cfg(neu)]
    fn umbenennen_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut u) = self.umbenennen.take() else { return };
        let t = self.theme;
        let (mut los, mut zu) = (false, false);
        let modal = egui::Modal::new(Id::unique("umbenennen")).show(ctx, |ui| {
            ui.set_width(360.0);
            ui.label(RichText::new(format!("{}: {}", tr("Überall umbenennen"), u.alt)).size(17.0).color(t.strong));
            ui.add_space(8.0);
            let resp = input(ui, &mut u.neu, tr("Neuer Name"));
            if std::mem::take(&mut u.frisch) {
                resp.request_focus();
                set_cursor(ctx, resp.id, u.neu.chars().count());
            }
            if resp.changed() {
                u.fehler = None;
            }
            los |= resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if let Some(e) = u.fehler {
                ui.add_space(6.0);
                ui.add(egui::Label::new(RichText::new(tr(e)).color(t.red)).wrap());
            }
            ui.add_space(12.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                los |= ui.add(egui::Button::new(RichText::new(tr("Umbenennen")).color(t.on_accent)).fill(t.accent)).clicked();
                zu |= ui.button(tr("Abbrechen")).clicked();
            });
        });
        if los {
            match self.umbenennen_jetzt(ctx, &u) {
                Ok(()) => return,
                Err(e) => {
                    u.fehler = Some(e);
                    u.frisch = true;
                }
            }
        }
        if !zu && !modal.should_close() {
            self.umbenennen = Some(u);
        }
    }

    /// Speichert alles, benennt um und merkt sich den alten Stand: macht es Fehler, nimmt der nächste Check es zurück.
    #[cfg(neu)]
    fn umbenennen_jetzt(&mut self, ctx: &egui::Context, u: &Umbenennen) -> Result<(), &'static str> {
        self.ensure_wissen();
        let plan = self.umbenennen_plan(&u.datei, u.byte, &u.neu)?;
        let vorher = self.problems.iter().filter(|p| p.is_error).count();
        if !plan.lokal && vorher > 0 {
            return Err("Erst die Fehler im Projekt beheben, sonst kann Syntax nicht prüfen, ob das Umbenennen stimmt");
        }
        let mut dateien = Vec::new();
        for f in &self.files {
            let edits: Vec<&backend::Edit> = plan.edits.iter().filter(|e| e.path == f.path).collect();
            if !edits.is_empty() {
                dateien.push((f.path.clone(), f.text.clone(), backend::apply_edits(&f.text, &edits)));
            }
        }
        for n in 0..dateien.len() {
            let (path, _, neu) = &dateien[n];
            let Some(i) = self.files.iter().position(|f| f.path == *path) else { continue };
            self.files[i].text = neu.clone();
            if !self.save_file(ctx, i) {
                // Platte voll, Datei gesperrt …: die schon geschriebenen wieder zurück
                for (path, alt, _) in &dateien[..=n] {
                    if let Some(i) = self.files.iter().position(|f| f.path == *path) {
                        self.files[i].text = alt.clone();
                        if self.files[i].dirty() {
                            self.save_file(ctx, i);
                        }
                    }
                }
                return Err("Speichern ging nicht, es bleibt beim alten Namen");
            }
        }
        for p in &mut self.problems {
            p.fixes.clear(); // die Stellen passen nicht mehr, bis der neue Check da ist
        }
        let n = dateien.len();
        if n > 0 {
            self.rueckweg.push(Rueckweg { dateien, vorher, stufe: 3, ganz: true });
            self.after_save();
            self.notify(ctx, &format!("{} → {}: {n} {}", u.alt, u.neu, tr(if n == 1 { "Datei" } else { "Dateien" })));
        }
        Ok(())
    }

    fn after_save(&mut self) {
        self.refresh_git();
        self.start_check();
    }

    /// Ordner mit der Cargo.toml für die offene Datei: der geöffnete Ordner, ein Ordner darüber
    /// (nur `src` geöffnet) oder ein Unterordner (ganzer Desktop geöffnet, Datei liegt in `dc_rust/src`).
    fn cargo_dir(&self) -> Option<PathBuf> {
        let root = self.root.as_ref()?;
        let start = self.active.map_or_else(|| root.clone(), |i| root.join(&self.files[i].path));
        start.ancestors().chain(root.ancestors()).find(|d| d.join("Cargo.toml").is_file()).map(Path::to_path_buf)
    }

    /// cargo check im Hintergrund; füllt danach Probleme und Ausgabe.
    fn start_check(&mut self) {
        let Some(dir) = self.cargo_dir() else {
            // ein reines Python- oder Web-Projekt braucht keins
            let ohne_rust = !self.files.is_empty() && !self.files.iter().any(|f| f.path.ends_with(".rs"));
            self.output = if ohne_rust { Vec::new() } else { vec![tr("Kein Cargo-Projekt gefunden: öffne den Ordner mit der Cargo.toml, dann prüft Syntax beim Speichern.").to_owned()] };
            return;
        };
        if self.checking {
            self.check_again = true;
            return;
        }
        self.checking = true;
        self.output = vec![tr("cargo check läuft …").into()];
        self.check_dir = dir.clone();
        self.check_texte = self.files.iter().filter(|f| f.on_disk).map(|f| (f.path.clone(), f.saved.clone())).collect();
        let clippy = self.clippy && *self.has_clippy.get_or_insert_with(backend::has_clippy);
        backend::cargo_check(dir, clippy, self.tx.clone(), self.wake.clone());
    }

    /// `git status` im Hintergrund, das Ergebnis kommt als `Msg::Git`
    fn refresh_git(&mut self) {
        let Some(root) = self.root.clone() else { return };
        if self.git_laeuft {
            self.git_nochmal = true;
            return;
        }
        self.git_laeuft = true;
        backend::git_starten(root, self.tx.clone(), self.wake.clone());
    }

    /// Fenster schließen: bei ungespeicherten Dateien erst nachfragen.
    fn handle_close(&mut self, ctx: &egui::Context) {
        if !ctx.input(|i| i.viewport().close_requested()) {
            return;
        }
        if !self.quitting && self.files.iter().any(File::dirty) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.quit_dialog = Some(Action::Quit);
            return;
        }
        if let Some(setup) = self.update_setup.take() {
            if let Err(e) = update::installieren(&setup, self.root.as_deref()) {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                self.quitting = false;
                self.notify(ctx, &format!("{}: {e}", tr("Update fehlgeschlagen")));
                return;
            }
        }
        if let Some(pid) = self.term_pid.take() {
            backend::kill_tree(pid); // sonst läuft z. B. cargo run nach dem Beenden weiter
        }
    }

    /// Reagiert auf das, was die Update-Suche im Hintergrund gefunden oder geladen hat.
    fn update_weiter(&mut self, ctx: &egui::Context) {
        use update::Stand;
        match self.update.stand() {
            Stand::Aktuell => {
                self.update.setze(Stand::Nichts);
                self.notify(ctx, &format!("{} ({})", tr("Syntax ist aktuell"), env!("CARGO_PKG_VERSION")));
            }
            Stand::Fehler(e, neu) => {
                self.update.setze(neu.map_or(Stand::Nichts, Stand::Da));
                self.notify(ctx, &format!("{}: {e}", tr("Update fehlgeschlagen")));
            }
            Stand::Bereit(neu, setup) => {
                // Normal schließen: so kommt bei ungespeicherten Dateien erst die Rückfrage. Bei "Abbrechen" bleibt der Knopf.
                self.update.setze(Stand::Da(neu));
                self.update_setup = Some(setup);
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            _ => {}
        }
    }

    fn quit_dialog_ui(&mut self, ctx: &egui::Context) {
        let Some(danach) = self.quit_dialog else { return };
        let t = self.theme;
        let n = self.files.iter().filter(|f| f.dirty()).count();
        let mut quit = false;
        let modal = egui::Modal::new(Id::unique("quit_dialog")).show(ctx, |ui| {
            ui.set_width(360.0);
            let title = if n == 1 { tr("1 Datei ist nicht gespeichert").to_owned() } else { format!("{n} {}", tr("Dateien sind nicht gespeichert")) };
            ui.label(RichText::new(title).size(17.0).color(t.strong));
            ui.add_space(4.0);
            ui.label(tr(if danach == Action::Quit { "Vor dem Beenden speichern?" } else { "Vorher speichern?" }));
            ui.add_space(12.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let save = egui::Button::new(RichText::new(tr("Speichern")).color(t.on_accent)).fill(t.accent);
                if ui.add(save).clicked() {
                    quit = self.save_all(ctx);
                    if !quit {
                        self.quit_dialog = None;
                    }
                }
                if ui.button(tr("Nicht speichern")).clicked() {
                    quit = true;
                }
                if ui.button(tr("Abbrechen")).clicked() {
                    self.quit_dialog = None;
                }
            });
        });
        if modal.should_close() {
            self.quit_dialog = None;
        }
        if self.quit_dialog.is_none() && !quit {
            self.update_setup = None; // abgebrochen: beim nächsten normalen Beenden nicht überraschend updaten
        }
        if quit {
            self.quit_dialog = None;
            match danach {
                Action::OpenFolder => self.pick_folder(ctx),
                Action::CloseFolder => self.close_folder(ctx),
                _ => {
                    self.quitting = true;
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
        }
    }

    /// Neue Datei in einem Ordner, z. B. "src/" ("" = ganz oben). Danach direkt umbenennen.
    fn new_file_in(&mut self, folder: &str) {
        self.creating = Some((folder.to_owned(), String::new()));
        self.create_focus = true;
        self.sidebar = true;
        self.view = View::Explorer;
        self.settings = false;
        self.open_dirs.extend(ancestors(folder));
    }

    /// Legt die im Baum getippte Datei an; ohne Endung wird sie .rs, "ordner/x" legt den Ordner mit an.
    fn finish_create(&mut self, ctx: &egui::Context, folder: &str, name: &str) {
        let mut name = name.trim().trim_matches('/').to_owned();
        if name.is_empty() {
            return;
        }
        if !name.rsplit('/').next().unwrap_or("").contains('.') {
            name += ".rs";
        }
        let path = format!("{folder}{name}");
        if name.contains('\\') || path.split('/').any(|p| p.is_empty() || p == "..") {
            self.notify(ctx, tr("Das ist kein gültiger Dateiname"));
            return;
        }
        if self.files.iter().any(|f| f.path == path) {
            self.notify(ctx, tr("Den Namen gibt's hier schon"));
            return;
        }
        let mut file = File::new(&path, "");
        if let Some(root) = &self.root {
            if let Err(e) = backend::anlegen(root, &path) {
                let msg = if e.kind() == std::io::ErrorKind::AlreadyExists { tr("Den Namen gibt's hier schon").to_owned() } else { format!("{}: {e}", tr("Konnte nicht angelegt werden")) };
                self.notify(ctx, &msg);
                return;
            }
            file.on_disk = true;
        }
        self.files.push(file);
        self.open_dirs.extend(ancestors(&path));
        self.open(self.files.len() - 1);
        self.refresh_git();
    }

    /// Hängt eine Zahl an, falls es den Pfad schon gibt: neu.rs -> neu-2.rs
    fn free_path(&self, path: &str) -> String {
        let name_start = path.rfind('/').map_or(0, |k| k + 1);
        let dot = path[name_start..].rfind('.').filter(|k| *k > 0).map_or(path.len(), |k| name_start + k);
        let (stem, ending) = path.split_at(dot);
        let mut result = path.to_owned();
        let mut n = 2;
        while self.files.iter().any(|f| f.path == result) || self.root.as_ref().is_some_and(|r| r.join(&result).exists()) {
            result = format!("{stem}-{n}{ending}");
            n += 1;
        }
        result
    }

    fn start_rename(&mut self, i: usize) {
        self.rename = Some((i, self.files[i].name().to_owned()));
        self.rename_focus = true;
        self.view = View::Explorer;
        self.sidebar = true;
        // Alle Ordner über der Datei aufklappen, sonst sieht man das Textfeld nicht
        let path = self.files[i].path.clone();
        for (k, _) in path.match_indices('/') {
            self.open_dirs.insert(path[..k].to_owned());
        }
    }

    fn finish_rename(&mut self, ctx: &egui::Context, i: usize, new_name: &str) {
        let new_name = new_name.trim();
        let old = self.files[i].path.clone();
        let folder = &old[..old.len() - self.files[i].name().len()];
        let new = format!("{folder}{new_name}");
        if new == old {
            return;
        }
        if new_name.is_empty() || new_name.contains(['/', '\\']) {
            self.notify(ctx, "Das ist kein gültiger Dateiname");
        } else if self.files.iter().any(|f| f.path == new) {
            self.notify(ctx, "Den Namen gibt's hier schon");
        } else {
            if let (Some(root), true) = (self.root.clone(), self.files[i].on_disk) {
                if let Err(e) = backend::umbenennen(&root, &old, &new) {
                    let msg = if e.kind() == std::io::ErrorKind::AlreadyExists { tr("Den Namen gibt's hier schon").to_owned() } else { format!("Umbenennen fehlgeschlagen: {e}") };
                    self.notify(ctx, &msg);
                    return;
                }
            }
            self.files[i].path = new;
            self.plugin_pruefen(i);
            self.refresh_git();
        }
    }

    fn delete_file(&mut self, ctx: &egui::Context, i: usize) {
        if let (Some(root), true) = (self.root.clone(), self.files[i].on_disk) {
            if let Err(e) = std::fs::remove_file(root.join(&self.files[i].path)) {
                self.notify(ctx, &format!("Löschen fehlgeschlagen: {e}"));
                return;
            }
        }
        self.forget_file(i);
    }

    /// Datei aus Liste, Tabs und Änderungen nehmen (auf der Platte ist sie schon weg)
    fn forget_file(&mut self, i: usize) {
        self.close(i);
        let file = self.files.remove(i);
        self.changes.retain(|c| c.path != file.path);
        self.problems.retain(|p| p.path != file.path || plugins::fuer(&p.path).is_none());
        self.rename = None;
        if self.confirm_delete == Some(i) {
            self.confirm_delete = None;
        }
        // Alle Dateien dahinter sind eine Nummer nach vorne gerutscht
        for k in self.tabs.iter_mut().chain(self.active.iter_mut()).chain(self.confirm_delete.iter_mut()) {
            if *k > i {
                *k -= 1;
            }
        }
    }

    fn delete_dialog(&mut self, ctx: &egui::Context) {
        let Some(i) = self.confirm_delete else { return };
        let t = self.theme;
        let modal = egui::Modal::new(Id::unique("delete_dialog")).show(ctx, |ui| {
            ui.set_width(320.0);
            ui.label(RichText::new(format!("{}: {}?", tr("Löschen"), self.files[i].name())).size(17.0).color(t.strong));
            ui.add_space(4.0);
            ui.label(tr("Das kannst du nicht rückgängig machen."));
            ui.add_space(12.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let red = egui::Button::new(RichText::new(tr("Löschen")).color(Color32::WHITE)).fill(hex(0xc42b1c));
                if ui.add(red).clicked() {
                    self.delete_file(ctx, i);
                    self.confirm_delete = None;
                }
                if ui.button(tr("Abbrechen")).clicked() {
                    self.confirm_delete = None;
                }
            });
        });
        if modal.should_close() {
            self.confirm_delete = None;
        }
    }

    fn open(&mut self, i: usize) {
        if !self.tabs.contains(&i) {
            self.tabs.push(i);
        }
        if self.active != Some(i) {
            self.active = Some(i);
            self.cursor = (1, 1);
            self.plugin_pruefen(i);
        }
    }

    fn close(&mut self, i: usize) {
        let Some(pos) = self.tabs.iter().position(|t| *t == i) else { return };
        self.tabs.remove(pos);
        if self.active == Some(i) {
            self.active = self.tabs.get(pos).or(self.tabs.last()).copied();
            self.cursor = (1, 1);
        }
    }

    fn open_palette(&mut self, start: &str) {
        self.palette = Some(start.into());
        self.palette_sel = 0;
        self.palette_fresh = true;
    }

    fn notify(&mut self, ctx: &egui::Context, msg: &str) {
        self.toast = Some((uebersetzt(msg), ctx.input(|i| i.time) + 3.5));
    }

    fn shortcuts(&mut self, ctx: &egui::Context) -> Option<Action> {
        if self.recording.is_some() {
            return None; // die Einstellungsseite nimmt gerade eine neue Kombi auf
        }
        // Kombis mit mehr Zusatztasten zuerst, sonst schnappt sich Strg+P auch Strg+Umschalt+P
        let mut keys = self.keys.clone();
        let count = |m: Modifiers| u8::from(m.command || m.ctrl) + u8::from(m.shift) + u8::from(m.alt);
        keys.sort_by_key(|(_, s)| std::cmp::Reverse(count(s.modifiers)));
        ctx.input_mut(|i| {
            // Strg+Umschalt+X kommt bei egui als "Ausschneiden" an, also hier abfangen
            if i.modifiers.command && i.modifiers.shift && i.events.contains(&egui::Event::Cut) {
                let cs_x = KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::X);
                if let Some((a, _)) = keys.iter().find(|(_, s)| *s == cs_x) {
                    i.events.retain(|e| *e != egui::Event::Cut);
                    return Some(*a);
                }
            }
            keys.iter().find(|(_, s)| i.consume_shortcut(s)).map(|(a, _)| *a)
        })
    }

    fn key_hint(&self, a: Action) -> String {
        self.keys.iter().find(|(b, _)| *b == a).map(|(_, s)| key_text(s)).unwrap_or_default()
    }

    fn set_theme(&mut self, ctx: &egui::Context, name: &str) {
        if let Some(t) = Theme::named(name) {
            self.theme = t;
            self.theme_name = name.to_owned();
            t.apply(ctx);
        }
    }

    fn save_settings(&self) {
        let Some(path) = settings_path() else { return };
        let v = serde_json::json!({
            "theme": self.theme_name,
            "font_size": self.font_size,
            "minimap": self.minimap,
            "keys": keys_to_json(&self.keys),
            "code_font": self.code_font,
            "ui_font": self.ui_font,
            "english": english(),
            "explain": self.explain,
            "clippy": self.clippy,
            "update": self.update_beim_start,
            "format": self.format_beim_speichern,
            "db_dir": self.db_dir,
        });
        // shortcut: Fehler beim Speichern der Einstellungen werden verschluckt, nur Komfort-Daten
        let _ = std::fs::create_dir_all(path.parent().unwrap_or(&path));
        let _ = std::fs::write(&path, serde_json::to_string_pretty(&v).unwrap_or_default());
    }

    fn load_settings(&mut self, ctx: &egui::Context) {
        let Some(text) = settings_path().and_then(|p| std::fs::read_to_string(p).ok()) else { return };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else { return };
        if let Some(name) = v["theme"].as_str() {
            self.set_theme(ctx, name);
        }
        if let Some(f) = v["font_size"].as_f64() {
            self.font_size = (f as f32).clamp(8.0, 32.0);
        }
        if let Some(m) = v["minimap"].as_bool() {
            self.minimap = m;
        }
        if v["keys"].is_array() {
            self.keys = keys_from_json(&v["keys"]);
        }
        for (key, field) in [("code_font", &mut self.code_font), ("ui_font", &mut self.ui_font), ("db_dir", &mut self.db_dir)] {
            if let Some(x) = v[key].as_str() {
                *field = x.to_owned();
            }
        }
        for (key, field) in [("explain", &mut self.explain), ("clippy", &mut self.clippy), ("update", &mut self.update_beim_start), ("format", &mut self.format_beim_speichern)] {
            if let Some(b) = v[key].as_bool() {
                *field = b;
            }
        }
        ENGLISH.store(v["english"].as_bool().unwrap_or(false), std::sync::atomic::Ordering::Relaxed);
    }
}

//  Titel, Aktivitätsleiste, Status 

impl App {
    fn title_bar(&mut self, root: &mut Ui, ctx: &egui::Context, act: &mut Option<Action>) {
        let t = self.theme;
        egui::Panel::top("title").exact_size(40.0).frame(Frame::new().fill(t.chrome)).show(root, |ui| {
            let full = ui.max_rect();
            let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
            let drag = ui.interact(full, Id::unique("title_drag"), Sense::click_and_drag());
            if drag.double_clicked() {
                ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
            } else if drag.drag_started_by(egui::PointerButton::Primary) {
                ctx.send_viewport_cmd(ViewportCommand::StartDrag);
            }

            // Logo und Name links
            let mut left =
                ui.new_child(UiBuilder::new().max_rect(full).layout(Layout::left_to_right(Align::Center)));
            left.add_space(12.0);
            let (r, _) = left.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
            paint_logo(left.painter(), r, &t);
            left.add_space(2.0);
            let name = left.label(RichText::new("syntax").size(14.0).color(t.strong).strong());
            let menu_end = name.rect.right();

            // Fensterknöpfe rechts
            let mut right =
                ui.new_child(UiBuilder::new().max_rect(full).layout(Layout::right_to_left(Align::Center)));
            right.spacing_mut().item_spacing.x = 0.0;
            let wb = vec2(46.0, 40.0);
            if icon_button(&mut right, ic::X, 15.0, wb, "Schließen", &t, Some(hex(0xc42b1c))).clicked() {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            let max_icon = if maximized { ic::COPY } else { ic::SQUARE };
            if icon_button(&mut right, max_icon, 13.0, wb, "Maximieren", &t, None).clicked() {
                ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
            }
            if icon_button(&mut right, ic::MINUS, 15.0, wb, "Minimieren", &t, None).clicked() {
                ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
            }
            right.add_space(8.0);
            let lb = vec2(28.0, 26.0);
            if icon_button(&mut right, ic::SQUARE_SPLIT_VERTICAL, 17.0, lb, "Panel (Strg+J)", &t, None).clicked() {
                *act = Some(Action::TogglePanel);
            }
            if icon_button(&mut right, ic::SIDEBAR_SIMPLE, 17.0, lb, "Seitenleiste (Strg+B)", &t, None).clicked() {
                *act = Some(Action::ToggleSidebar);
            }
            let right_start = full.right() - 3.0 * wb.x - 8.0 - 2.0 * lb.x;

            // Suchfeld: mittig, weicht bei schmalen Fenstern den Menüs aus
            let (lo, hi) = (menu_end + 12.0, right_start - 12.0);
            let w = (hi - lo).min(360.0);
            if w > 110.0 {
                let cx = full.center().x.clamp(lo + w / 2.0, hi - w / 2.0);
                let r = Rect::from_center_size(pos2(cx, full.center().y), vec2(w, 26.0));
                let resp = ui
                    .interact(r, Id::unique("command_center"), Sense::click())
                    .on_hover_text(tr("Strg+P  ·  Befehle: Strg+Umschalt+P"));
                let bg = if resp.hovered() { t.selected } else { t.hover };
                ui.painter().rect_filled(r, 13.0, bg);
                let label = match self.active {
                    Some(i) => format!("{}  {}", ic::MAGNIFYING_GLASS, self.files[i].name()),
                    None => format!("{}  {}", ic::MAGNIFYING_GLASS, tr("Datei oder Befehl suchen")),
                };
                ui.painter().text(r.center(), Align2::CENTER_CENTER, label, FontId::proportional(13.0), t.dim);
                if resp.clicked() {
                    *act = Some(Action::QuickOpen);
                }
            }
        });
    }

    fn activity_bar(&mut self, root: &mut Ui, act: &mut Option<Action>) {
        let t = self.theme;
        let badge = self.changes.len();
        let panel = egui::Panel::left("activity").exact_size(56.0).resizable(false);
        panel.frame(Frame::new().fill(t.chrome)).show(root, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.add_space(6.0);
            for (view, icon, tip) in [
                (View::Explorer, ic::FILES, "Dateien"),
                (View::Search, ic::MAGNIFYING_GLASS, "Suche"),
                (View::Git, ic::GIT_BRANCH, "Git"),
                (View::Analyze, ic::SPARKLE, "Analyse"),
                (View::Extensions, ic::PUZZLE_PIECE, "Plugins"),
            ] {
                let (cell, resp) = ui.allocate_exact_size(vec2(56.0, 44.0), Sense::click());
                let r = Rect::from_center_size(cell.center(), vec2(40.0, 40.0));
                let on = self.sidebar && self.view == view;
                if on || resp.hovered() {
                    ui.painter().rect_filled(r, 10.0, if on { t.selected } else { t.hover });
                }
                let col = if on { t.accent } else if resp.hovered() { t.strong } else { t.dim };
                ui.painter().text(r.center(), Align2::CENTER_CENTER, icon, FontId::proportional(21.0), col);
                if view == View::Git && badge > 0 {
                    let c = r.center() + vec2(10.0, 9.0);
                    ui.painter().circle_filled(c, 8.0, t.accent);
                    ui.painter().text(c, Align2::CENTER_CENTER, badge, FontId::proportional(10.0), t.on_accent);
                }
                if resp.on_hover_text(tr(tip)).clicked() {
                    *act = Some(if on { Action::ToggleSidebar } else { Action::ShowView(view) });
                }
            }
            ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
                ui.add_space(6.0);
                ui.visuals_mut().button_frame = false;
                if icon_button(ui, ic::GEAR, 21.0, vec2(40.0, 40.0), "Einstellungen (Strg+,)", &t, None).clicked() {
                    *act = Some(Action::OpenSettings);
                }
            });
        });
    }

    fn status_bar(&mut self, root: &mut Ui, act: &mut Option<Action>) {
        let t = self.theme;
        let errors = self.problems.iter().filter(|p| p.is_error).count();
        let warnings = self.problems.len() - errors;
        egui::Panel::bottom("status").exact_size(24.0).frame(Frame::new().fill(t.chrome)).show(root, |ui| {
            let item = |ui: &mut Ui, text: String| {
                let text = RichText::new(text).size(12.0).color(t.fg);
                ui.add(egui::Button::new(text).frame_when_inactive(false)).clicked()
            };
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.spacing_mut().button_padding = vec2(6.0, 2.0);
            ui.horizontal_centered(|ui| {
                ui.add_space(4.0);
                if item(ui, format!("{} {errors}  {} {warnings}", ic::X_CIRCLE, ic::WARNING)) {
                    self.panel = true;
                    self.panel_tab = PanelTab::Problems;
                }
                let n = self.problems.iter().filter(|p| !p.fixes.is_empty()).count();
                if n > 0 && item(ui, format!("{}  {} ({n})", ic::WRENCH, tr("Alle beheben"))) {
                    *act = Some(Action::FixAll);
                }
                // Der erste Check eines Projekts baut alle Crates: ohne Anzeige sieht das aus wie "keine Fehler"
                let stand = if self.checking { Some(tr("prüft …")) } else { self.output.first().filter(|l| l.starts_with(tr("Kein Cargo-Projekt"))).map(|_| tr("kein Cargo-Projekt")) };
                if let Some(s) = stand {
                    if item(ui, s.to_owned()) {
                        self.panel = true;
                        self.panel_tab = PanelTab::Output;
                    }
                }
                match self.update.stand() {
                    update::Stand::Da(neu) => {
                        let knopf = egui::Button::new(RichText::new(format!("{}  {} {}", ic::DOWNLOAD_SIMPLE, tr("Update auf"), neu.version)).size(12.0).color(t.on_accent)).fill(t.accent);
                        if ui.add(knopf).on_hover_text(tr("Lädt das Update und startet Syntax mit deinem Projekt neu")).clicked() {
                            *act = Some(Action::InstallUpdate);
                        }
                    }
                    update::Stand::Laedt(_) => {
                        ui.label(RichText::new(tr("Update wird geladen …")).size(12.0));
                    }
                    _ => {}
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_space(6.0);
                    if item(ui, if t.dark { ic::SUN } else { ic::MOON }.into()) {
                        *act = Some(Action::ToggleTheme);
                    }
                    if let Some(a) = self.active.and_then(|i| self.laden.fehlt(self.files[i].name())) {
                        if self.laden.laedt(&a.kopf.name) {
                            ui.add(egui::Spinner::new().size(13.0));
                        } else {
                            let knopf = egui::Button::new(RichText::new(format!("{}  {}", ic::DOWNLOAD_SIMPLE, a.kopf.name)).size(12.0).color(t.on_accent)).fill(t.accent);
                            if ui.add(knopf).on_hover_text(format!("{} ({} KB)", tr("Plugin laden"), a.kb)).clicked() {
                                self.plugin_holen(a);
                            }
                        }
                        ui.add_space(8.0);
                    }
                    if let Some(i) = self.active {
                        let (l, c) = self.cursor;
                        for s in [
                            tr(&language(self.files[i].name())).to_owned(),
                            "UTF-8".to_owned(),
                            format!("{} {l}, {} {c}", tr("Zeile"), tr("Spalte")),
                        ] {
                            ui.label(RichText::new(s).size(12.0));
                            ui.add_space(12.0);
                        }
                    }
                });
            });
        });
    }
}

//  Seitenleiste 

impl App {
    fn side_bar(&mut self, root: &mut Ui, act: &mut Option<Action>) {
        let t = self.theme;
        let panel = egui::Panel::left("sidebar").default_size(250.0).size_range(180.0..=480.0);
        panel.frame(Frame::new().fill(t.chrome)).show(root, |ui| {
            let title = match self.view {
                View::Explorer => "Dateien",
                View::Search => "Suche",
                View::Git => "Git",
                View::Analyze => "Analyse",
                View::Extensions => "Plugins",
            };
            ui.horizontal(|ui| {
                ui.set_height(48.0);
                ui.add_space(16.0);
                ui.label(RichText::new(tr(title)).size(15.0).color(t.strong).strong());
                if self.view == View::Explorer {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_space(8.0);
                        let s = vec2(24.0, 24.0);
                        if self.root.is_some() {
                            if icon_button(ui, ic::FOLDER_MINUS, 16.0, s, tr("Projekt schließen"), &t, None).clicked() {
                                *act = Some(Action::CloseFolder);
                            }
                            if icon_button(ui, ic::FOLDER_OPEN, 16.0, s, tr("Anderes Projekt öffnen (Strg+O)"), &t, None).clicked() {
                                *act = Some(Action::OpenFolder);
                            }
                        }
                        if icon_button(ui, ic::ARROWS_IN_LINE_VERTICAL, 16.0, s, "Ordner einklappen", &t, None).clicked() {
                            self.open_dirs.clear();
                        }
                        if icon_button(ui, ic::FILE_PLUS, 16.0, s, "Neue Rust-Datei", &t, None).clicked() {
                            *act = Some(Action::NewFile);
                        }
                    });
                }
            });
            ScrollArea::vertical().id_salt(title).auto_shrink([false, false]).show(ui, |ui| match self.view {
                View::Explorer => {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    if self.laedt {
                        padded(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(RichText::new(tr("Projekt wird geladen …")).size(13.0).color(t.dim));
                            });
                        });
                    } else if self.files.is_empty() {
                        padded(ui, |ui| {
                            ui.label(RichText::new(tr("Noch keine Dateien")).size(13.0).color(t.dim));
                            ui.add_space(4.0);
                            ui.spacing_mut().button_padding = vec2(0.0, 3.0);
                            if link(ui, ic::FOLDER_OPEN, "Ordner öffnen", &t).clicked() {
                                *act = Some(Action::OpenFolder);
                            }
                            if link(ui, ic::FILE_PLUS, "Neue Datei", &t).clicked() {
                                *act = Some(Action::NewFile);
                            }
                        });
                    }
                    self.tree(ui, "", 0, act);
                    // Rechtsklick auf die leere Fläche unter den Dateien
                    let rest = ui.allocate_response(ui.available_size(), Sense::click());
                    rest.context_menu(|ui| {
                        ui.set_min_width(180.0);
                        if ui.button(format!("{}  {}", ic::FILE_PLUS, tr("Neue Rust-Datei"))).clicked() {
                            *act = Some(Action::NewFile);
                            ui.close();
                        }
                    });
                }
                View::Search => padded(ui, |ui| self.search_view(ui, act)),
                View::Git => padded(ui, |ui| self.git_view(ui, act)),
                View::Analyze => padded(ui, |ui| self.analyze_view(ui, act)),
                View::Extensions => ScrollArea::vertical().id_salt("plugins").show(ui, |ui| padded(ui, |ui| self.extensions_view(ui))).inner,
            });
        });
    }

    /// Zeichnet einen Ordner rekursiv; die Struktur ergibt sich aus den Dateipfaden.
    fn tree(&mut self, ui: &mut Ui, prefix: &str, depth: usize, act: &mut Option<Action>) {
        let t = self.theme;
        let mut dirs = BTreeSet::new();
        let mut files = Vec::new();
        for (i, f) in self.files.iter().enumerate() {
            if let Some(rest) = f.path.strip_prefix(prefix) {
                match rest.split_once('/') {
                    Some((d, _)) => {
                        dirs.insert(d.to_owned());
                    }
                    None => files.push((rest.to_owned(), i)),
                }
            }
        }
        files.sort();
        let indent = 10.0 + depth as f32 * 14.0;
        if let Some((folder, mut name)) = self.creating.take_if(|(f, _)| f == prefix) {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
            row_text(ui, r, indent + 16.0, ic::FILE_PLUS, 16.0, t.accent);
            let field = Rect::from_min_max(pos2(r.left() + indent + 34.0, r.top() + 2.0), r.max - vec2(8.0, 2.0));
            let edit = TextEdit::singleline(&mut name).hint_text(tr("name  (wird .rs)")).margin(Margin::symmetric(6, 3));
            let edit = ui.put(field, edit);
            if std::mem::take(&mut self.create_focus) {
                edit.request_focus();
            }
            let enter = ui.input(|i| i.key_pressed(Key::Enter));
            let esc = ui.input(|i| i.key_pressed(Key::Escape));
            if !edit.lost_focus() {
                self.creating = Some((folder, name));
            } else if !esc && (enter || !name.trim().is_empty()) {
                self.finish_create(ui.ctx(), &folder, &name);
            }
        }
        for d in dirs {
            let path = format!("{prefix}{d}");
            let open = self.open_dirs.contains(&path);
            let (r, resp) = list_row(ui, 23.0, false, &t);
            let caret = if open { ic::CARET_DOWN } else { ic::CARET_RIGHT };
            let icon = if open { ic::FOLDER_OPEN } else { ic::FOLDER };
            row_text(ui, r, indent, caret, 12.0, t.dim);
            row_text(ui, r, indent + 16.0, icon, 16.0, t.yellow);
            row_text(ui, r, indent + 38.0, &d, 13.5, t.fg);
            if resp.clicked() {
                if open {
                    self.open_dirs.remove(&path);
                } else {
                    self.open_dirs.insert(path.clone());
                }
            }
            resp.context_menu(|ui| {
                ui.set_min_width(180.0);
                if ui.button(format!("{}  {}", ic::FILE_PLUS, tr("Neue Rust-Datei"))).clicked() {
                    self.new_file_in(&format!("{path}/"));
                    ui.close();
                }
            });
            if open {
                self.tree(ui, &format!("{path}/"), depth + 1, act);
            }
        }
        for (name, i) in files {
            let (r, resp) = list_row(ui, 23.0, self.active == Some(i), &t);
            if !ui.is_rect_visible(r) && self.rename.as_ref().is_none_or(|(k, _)| *k != i) {
                continue;
            }
            let (icon, col) = file_icon(&name, &t);
            row_text(ui, r, indent + 16.0, &icon, 16.0, col);
            // Wird die Datei gerade umbenannt? Dann Textfeld statt Name zeigen
            if let Some((_, mut new_name)) = self.rename.take_if(|(k, _)| *k == i) {
                let field = Rect::from_min_max(pos2(r.left() + indent + 34.0, r.top() + 1.0), r.max - vec2(6.0, 1.0));
                let edit = TextEdit::singleline(&mut new_name).margin(Margin::symmetric(4, 2));
                let edit = ui.put(field, edit);
                if std::mem::take(&mut self.rename_focus) {
                    edit.request_focus();
                    set_cursor(ui.ctx(), edit.id, new_name.chars().count());
                }
                if !edit.lost_focus() {
                    self.rename = Some((i, new_name));
                } else if !ui.input(|inp| inp.key_pressed(Key::Escape)) {
                    self.finish_rename(ui.ctx(), i, &new_name);
                }
                ui.advance_cursor_after_rect(r);
                continue;
            }
            let change = self.changes.binary_search_by(|c| c.path.cmp(&self.files[i].path)).ok().map(|k| &self.changes[k]);
            let col = change.map_or(t.fg, |c| change_color(c.kind, &t));
            let clip = r.with_max_x(r.right() - 26.0);
            row_text(ui, clip, indent + 38.0, &name, 13.5, col);
            if let Some(c) = change {
                let pos = pos2(r.right() - 14.0, r.center().y);
                ui.painter().text(pos, Align2::CENTER_CENTER, c.kind, FontId::proportional(12.0), col);
            }
            if resp.clicked() {
                *act = Some(Action::OpenFile(i, None));
            }
            // Rechtsklick-Menü
            resp.context_menu(|ui| {
                ui.set_min_width(180.0);
                if ui.button(format!("{}  {}", ic::FILE_PLUS, tr("Neue Rust-Datei"))).clicked() {
                    self.new_file_in(prefix);
                    ui.close();
                }
                for (icon, label, a) in [
                    (ic::PENCIL_SIMPLE, "Umbenennen", Action::StartRename(i)),
                    (ic::COPY, "Duplizieren", Action::Duplicate(i)),
                ] {
                    if ui.button(format!("{icon}  {}", tr(label))).clicked() {
                        *act = Some(a);
                        ui.close();
                    }
                }
                if ui.button(format!("{}  {}", ic::LINK, tr("Pfad kopieren"))).clicked() {
                    ui.ctx().copy_text(format!("{prefix}{name}"));
                    ui.close();
                }
                ui.separator();
                if ui.button(RichText::new(format!("{}  {}", ic::TRASH, tr("Löschen"))).color(t.red)).clicked() {
                    *act = Some(Action::AskDelete(i));
                    ui.close();
                }
            });
        }
    }

    fn search_view(&mut self, ui: &mut Ui, act: &mut Option<Action>) {
        let t = self.theme;
        input(ui, &mut self.search, "Suchen");
        ui.checkbox(&mut self.match_case, tr("Groß-/Kleinschreibung"));
        if self.search.is_empty() {
            return;
        }
        let norm = |s: &str| if self.match_case { s.to_owned() } else { s.to_lowercase() };
        let needle = norm(&self.search);
        let mut total = 0;
        for (i, f) in self.files.iter().enumerate() {
            let hits: Vec<_> = f.text.lines().enumerate().filter(|(_, l)| norm(l).contains(&needle)).collect();
            if hits.is_empty() {
                continue;
            }
            total += hits.len();
            ui.add_space(6.0);
            let (icon, col) = file_icon(f.name(), &t);
            ui.horizontal(|ui| {
                ui.label(RichText::new(icon).color(col));
                ui.label(RichText::new(f.name()).strong());
                ui.label(RichText::new(hits.len().to_string()).color(t.dim));
            });
            for (n, line) in hits {
                let (r, resp) = list_row(ui, 21.0, false, &t);
                let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
                let at = |x| r.left_center() + vec2(x, 0.0);
                p.text(at(8.0), Align2::LEFT_CENTER, n + 1, FontId::monospace(11.0), t.dim);
                p.text(at(36.0), Align2::LEFT_CENTER, line.trim(), FontId::monospace(12.0), t.fg);
                if resp.clicked() {
                    *act = Some(Action::OpenFile(i, Some(n)));
                }
            }
        }
        ui.add_space(8.0);
        let msg = match total {
            0 => tr("Keine Ergebnisse").to_owned(),
            1 => tr("1 Zeile gefunden").to_owned(),
            n => format!("{n} {}", tr("Zeilen gefunden")),
        };
        ui.label(RichText::new(msg).color(t.dim));
    }

    fn git_view(&mut self, ui: &mut Ui, act: &mut Option<Action>) {
        let t = self.theme;
        let Some(root) = self.root.clone() else {
            ui.label(RichText::new(tr("Erst einen Ordner öffnen")).color(t.dim));
            return;
        };
        if !self.git_ok {
            ui.label(RichText::new(tr("Der Ordner ist kein Git-Repository")).color(t.dim));
            return;
        }
        input(ui, &mut self.commit_msg, "Commit-Nachricht");
        let ready = !self.commit_msg.trim().is_empty() && self.changes.iter().any(|c| c.staged);
        if primary_button(ui, &format!("{}  Commit", ic::CHECK), ready, &t)
            .on_disabled_hover_text(tr("Erst Nachricht schreiben und was bereitstellen"))
            .clicked()
        {
            let msg = self.commit_msg.trim().to_owned();
            match backend::git(&root, &["commit", "-m", &msg]) {
                Ok(_) => {
                    self.commit_msg.clear();
                    self.refresh_git();
                    self.notify(ui.ctx(), "Commit erstellt");
                }
                Err(e) => self.notify(ui.ctx(), &e),
            }
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().button_padding = vec2(0.0, 3.0);
            if link(ui, ic::ARROW_UP, "Push", &t).on_hover_text(self.key_hint(Action::GitPush)).clicked() {
                *act = Some(Action::GitPush);
            }
            ui.add_space(12.0);
            if link(ui, ic::ARROW_DOWN, "Pull", &t).on_hover_text(self.key_hint(Action::GitPull)).clicked() {
                *act = Some(Action::GitPull);
            }
        });
        let mut toggle = None; // (Pfad, war bereitgestellt)
        for (staged, title) in [(true, "Bereitgestellt"), (false, "Änderungen")] {
            if !self.changes.iter().any(|c| c.staged == staged) {
                continue;
            }
            ui.add_space(8.0);
            ui.label(RichText::new(tr(title)).size(12.0).color(t.dim));
            for c in self.changes.iter_mut().filter(|c| c.staged == staged) {
                let (r, resp) = list_row(ui, 24.0, false, &t);
                if !ui.is_rect_visible(r) {
                    continue;
                }
                let name = c.path.rsplit('/').next().unwrap_or(&c.path);
                let (icon, col) = file_icon(name, &t);
                row_text(ui, r, 6.0, &icon, 15.0, col);
                row_text(ui, r.with_max_x(r.right() - 48.0), 28.0, name, 13.5, t.fg);
                let kp = r.right_center() - vec2(10.0, 0.0);
                let kc = change_color(c.kind, &t);
                ui.painter().text(kp, Align2::CENTER_CENTER, c.kind, FontId::proportional(12.0), kc);
                let br = Rect::from_center_size(r.right_center() - vec2(34.0, 0.0), vec2(22.0, 22.0));
                let mut child = ui.new_child(UiBuilder::new().max_rect(br).id_salt((&c.path, "stage")));
                let (icon, tip) = if staged { (ic::MINUS, "Zurücknehmen") } else { (ic::PLUS, "Bereitstellen") };
                if icon_button(&mut child, icon, 14.0, br.size(), tip, &t, None).clicked() {
                    toggle = Some((c.path.clone(), c.staged));
                } else if resp.clicked() {
                    *act = self.files.iter().position(|f| f.path == c.path).map(|i| Action::OpenFile(i, None));
                }
            }
        }
        if let Some((path, staged)) = toggle {
            let args: &[&str] = if staged { &["restore", "--staged", "--"] } else { &["add", "--"] };
            if let Err(e) = backend::git(&root, &[args, &[path.as_str()]].concat()) {
                self.notify(ui.ctx(), &e);
            }
            self.refresh_git();
        }
        if self.changes.is_empty() {
            ui.add_space(8.0);
            ui.label(RichText::new(tr("Keine Änderungen")).color(t.dim));
        }
    }

    fn ensure_wissen(&mut self) {
        if self.wissen.is_none() {
            self.wissen = Some(analyse::Wissen::laden(std::path::Path::new(&self.db_dir)));
        }
        if let Some(Ok(w)) = &mut self.wissen {
            w.englisch = english();
        }
    }

    /// Seitenleiste "Analyse": erklärt Zeile/Auswahl und zeigt die Probleme der Datei.
    fn analyze_view(&mut self, ui: &mut Ui, act: &mut Option<Action>) {
        let t = self.theme;
        self.ensure_wissen();
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("Hinweise im Code")).color(t.fg));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if toggle(ui, &mut self.explain, &t).on_hover_text(self.key_hint(Action::ToggleExplain)).changed() {
                    self.save_settings();
                }
            });
        });
        ui.add(egui::Label::new(RichText::new(tr("Erklärungen stehen grau hinter der Zeile und landen nie in der Datei.")).size(12.0).color(t.dim)).wrap());
        let w = match &self.wissen {
            Some(Ok(w)) => w,
            Some(Err(e)) => {
                ui.add_space(10.0);
                ui.add(egui::Label::new(RichText::new(format!("{}\n{e}", tr("Rust-Datenbank nicht gefunden:"))).color(t.red)).wrap());
                ui.label(RichText::new(tr("Ordner in Einstellungen › Analyse ändern.")).size(12.0).color(t.dim));
                return;
            }
            None => return,
        };
        let Some(active) = self.active else {
            ui.add_space(10.0);
            ui.label(RichText::new(tr("Öffne eine Datei und klick in eine Zeile.")).color(t.dim));
            return;
        };
        let text = &self.files[active].text;
        let (a, b) = self.sel_lines;
        let lines: Vec<&str> = text.split('\n').skip(a).take(b - a + 1).take(200).collect();
        ui.add_space(12.0);
        let title = if a == b { format!("{} {}", tr("Zeile"), a + 1) } else { format!("{} {}–{}", tr("Zeilen"), a + 1, b + 1) };
        ui.label(RichText::new(title).size(13.0).color(t.dim).strong());
        let ort = self.root.as_deref().map(|r| (r, self.files[active].path.as_str()));
        // das Rust-Wissen gilt nur für Rust
        let rust = language(self.files[active].name()) == "Rust";
        let mut hints: Vec<analyse::Hinweis> = lines.iter().filter(|_| rust).flat_map(|l| w.zeile_in(l, text, ort)).collect();
        if a != b {
            if let Some(satz) = w.block_aus(&hints) {
                ui.add(egui::Label::new(RichText::new(satz).color(t.strong)).wrap());
                ui.add_space(6.0);
            }
        }
        let mut schon: Vec<analyse::Hinweis> = Vec::new();
        hints.retain(|h| {
            let neu = !schon.contains(h);
            if neu {
                schon.push(h.clone());
            }
            neu
        });
        if hints.is_empty() {
            ui.label(RichText::new(tr("Hier gibt's nichts zu erklären.")).color(t.dim));
        }
        for h in hints.iter().take(40) {
            ui.add_space(4.0);
            let chip = RichText::new(&h.code).monospace().size(12.0).color(t.accent).background_color(t.selected);
            ui.label(chip);
            ui.add(egui::Label::new(RichText::new(&h.text).color(t.fg)).wrap());
        }
        let path = &self.files[active].path;
        let probs: Vec<&Problem> = self.problems.iter().filter(|p| &p.path == path).collect();
        ui.add_space(14.0);
        let title = format!("{} ({})", tr("Probleme in dieser Datei"), probs.len());
        ui.label(RichText::new(title).size(13.0).color(t.dim).strong());
        for p in probs {
            let col = if p.is_error { t.red } else { t.yellow };
            let icon = if p.is_error { ic::X_CIRCLE } else { ic::WARNING };
            ui.add_space(4.0);
            let resp = ui.add(egui::Label::new(RichText::new(format!("{icon}  {} {}: {}", tr("Zeile"), p.line + 1, meldung(&p.msg))).color(col)).wrap().sense(Sense::click()));
            for h in &p.help {
                ui.add(egui::Label::new(RichText::new(format!("{}  {}", ic::LIGHTBULB, meldung(h))).size(12.5).color(t.fg)).wrap());
            }
            if !p.fixes.is_empty() && link(ui, ic::WRENCH, "Beheben", &t).clicked() {
                *act = self.problems.iter().position(|q| std::ptr::eq(q, p)).map(Action::FixProblem);
            }
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                *act = Some(Action::OpenFile(active, Some(p.line)));
            }
        }
    }

    fn extensions_view(&mut self, ui: &mut Ui) {
        let t = self.theme;
        input(ui, &mut self.ext_filter, tr("Plugins suchen"));
        ui.add_space(6.0);
        let needle = self.ext_filter.to_lowercase();
        ui.spacing_mut().item_spacing.y = 6.0;
        // Karte mit Symbol, Name und Beschreibung; rechts bleibt Platz für Schalter oder "bald"
        let karte = |ui: &mut Ui, icon: &str, farbe: Color32, name: &str, desc: &str| {
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 58.0), Sense::hover());
            ui.painter().rect_filled(r, 10.0, t.hover);
            let logo = Rect::from_min_size(r.min + vec2(10.0, 11.0), vec2(36.0, 36.0));
            ui.painter().rect_filled(logo, 9.0, t.selected);
            ui.painter().text(logo.center(), Align2::CENTER_CENTER, icon, FontId::proportional(19.0), farbe);
            let p = ui.painter().with_clip_rect(r.shrink(4.0).intersect(ui.clip_rect()));
            let x = logo.right() + 10.0;
            p.text(pos2(x, r.top() + 12.0), Align2::LEFT_TOP, name, FontId::proportional(13.5), t.strong);
            p.text(pos2(x, r.top() + 31.0), Align2::LEFT_TOP, tr(desc), FontId::proportional(12.0), t.dim);
            resp.on_hover_text(tr(desc));
            r
        };
        // installierte zuerst, danach alles, was es auf dem Server gibt
        let da = plugins::installiert();
        let liste = self.laden.liste();
        let passt = |k: &plugins::Kopf| k.name.to_lowercase().contains(&needle);
        let platz = |r: Rect| Rect::from_min_size(pos2(r.right() - 64.0, r.top() + 5.0), vec2(58.0, 26.0));
        let mut weg = None;
        let mut her = None;
        for s in da.iter().filter(|s| passt(&s.kopf)) {
            let r = karte(ui, &s.kopf.icon, s.kopf.farbe, &s.kopf.name, s.kopf.info());
            let mut kui = ui.new_child(UiBuilder::new().max_rect(platz(r)).id_salt(("plugin", &s.kopf.name)).layout(Layout::right_to_left(Align::Center)));
            if self.laden.laedt(&s.kopf.name) {
                kui.add(egui::Spinner::new().size(16.0));
                continue;
            }
            if icon_button(&mut kui, ic::TRASH, 15.0, vec2(26.0, 26.0), "Plugin entfernen", &t, None).clicked() {
                weg = Some(s);
            }
            if let Some(a) = liste.iter().find(|a| a.kopf.name == s.kopf.name && a.kopf.version > s.kopf.version && a.kopf.passt) {
                if icon_button(&mut kui, ic::ARROWS_CLOCKWISE, 15.0, vec2(26.0, 26.0), "Plugin aktualisieren", &t, None).clicked() {
                    her = Some(a);
                }
            }
        }
        for a in liste.iter().filter(|a| passt(&a.kopf) && !da.iter().any(|s| s.kopf.name == a.kopf.name)) {
            let info = if a.kopf.passt { a.kopf.info() } else { tr("Braucht ein neueres Syntax") };
            let r = karte(ui, &a.kopf.icon, a.kopf.farbe, &a.kopf.name, info);
            let mut kui = ui.new_child(UiBuilder::new().max_rect(platz(r)).id_salt(("plugin", &a.kopf.name)).layout(Layout::right_to_left(Align::Center)));
            if self.laden.laedt(&a.kopf.name) {
                kui.add(egui::Spinner::new().size(16.0));
            } else if a.kopf.passt && icon_button(&mut kui, ic::DOWNLOAD_SIMPLE, 17.0, vec2(26.0, 26.0), &format!("{} ({} KB)", tr("Plugin laden"), a.kb), &t, None).clicked() {
                her = Some(a);
            }
        }
        if let Some(a) = her {
            self.plugin_holen(a.clone());
        }
        if let Some(s) = weg {
            if let Some(dir) = plugin_ordner() {
                self.laden.entfernen(s, &dir);
            }
            self.problems.retain(|p| !s.zustaendig(&p.path));
        }
        if let Some(e) = self.laden.fehler() {
            ui.add(egui::Label::new(RichText::new(format!("{}: {}", tr("Plugins konnten nicht geladen werden"), tr(&e))).size(12.5).color(t.red)).wrap());
        }
        if self.laden.sucht() {
            ui.label(RichText::new(tr("Plugins werden gesucht …")).size(12.5).color(t.dim));
        } else if link(ui, ic::ARROWS_CLOCKWISE, "Neu suchen", &t).clicked() {
            self.laden.suchen(false, self.wake.clone());
        }
        ui.add_space(6.0);
        ui.add(egui::Label::new(RichText::new(tr("Geplant, kommt später von unserem Server")).size(12.5).color(t.dim)).wrap());
        for &(icon, name, desc) in PLUGINS.iter().filter(|p| p.1.to_lowercase().contains(&needle)) {
            let r = karte(ui, icon, t.accent, name, desc);
            let pill = Rect::from_min_size(pos2(r.right() - 52.0, r.top() + 10.0), vec2(42.0, 18.0));
            ui.painter().rect_filled(pill, 9.0, t.selection);
            ui.painter().text(pill.center(), Align2::CENTER_CENTER, tr("bald"), FontId::proportional(11.0), t.strong);
        }
    }
}

//  Unteres Panel 

impl App {
    fn bottom_panel(&mut self, root: &mut Ui, ctx: &egui::Context, act: &mut Option<Action>) {
        let t = self.theme;
        let problems_label = match self.problems.len() {
            0 => tr("Probleme").to_owned(),
            n => format!("{}  {n}", tr("Probleme")),
        };
        let max_h = (ctx.content_rect().height() * 0.6).max(100.0);
        let panel = egui::Panel::bottom("panel").resizable(true).default_size(210.0);
        panel.size_range(90.0..=max_h).frame(Frame::new().fill(t.chrome)).show(root, |ui| {
            ui.horizontal(|ui| {
                ui.set_height(34.0);
                ui.add_space(14.0);
                ui.spacing_mut().item_spacing.x = 18.0;
                for (tab, label) in [
                    (PanelTab::Problems, problems_label.as_str()),
                    (PanelTab::Output, "Ausgabe"),
                    (PanelTab::Terminal, "Terminal"),
                ] {
                    let on = self.panel_tab == tab;
                    let text = RichText::new(tr(label)).size(13.0).color(if on { t.strong } else { t.dim });
                    let resp = ui.add(egui::Label::new(text).sense(Sense::click()));
                    if on {
                        let y = resp.rect.bottom() + 5.0;
                        ui.painter().hline(resp.rect.x_range(), y, Stroke::new(1.5_f32, t.accent));
                    }
                    if resp.clicked() {
                        self.panel_tab = tab;
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    ui.add_space(8.0);
                    let s = vec2(26.0, 24.0);
                    if icon_button(ui, ic::X, 15.0, s, "Panel schließen", &t, None).clicked() {
                        *act = Some(Action::TogglePanel);
                    }
                    if let (PanelTab::Terminal, Some(pid)) = (self.panel_tab, self.term_pid) {
                        if icon_button(ui, ic::STOP, 15.0, s, "Befehl abbrechen", &t, Some(t.red)).clicked() {
                            backend::kill_tree(pid);
                        }
                    }
                    if self.panel_tab == PanelTab::Terminal
                        && icon_button(ui, ic::TRASH, 15.0, s, "Terminal leeren", &t, None).clicked()
                    {
                        self.term_lines.clear();
                    }
                });
            });
            Frame::new().inner_margin(Margin { left: 14, right: 8, top: 4, bottom: 6 }).show(ui, |ui| {
                ScrollArea::vertical()
                    .id_salt(self.panel_tab as u8)
                    .auto_shrink([false, false])
                    .stick_to_bottom(self.panel_tab == PanelTab::Terminal)
                    .show(ui, |ui| match self.panel_tab {
                        PanelTab::Terminal => self.terminal(ui),
                        PanelTab::Output => {
                            if self.output.is_empty() {
                                ui.label(RichText::new(tr("Noch keine Ausgabe")).color(t.dim));
                            }
                            for line in &self.output {
                                ui.label(RichText::new(line).monospace());
                            }
                        }
                        PanelTab::Problems => self.problems(ui, act),
                    });
            });
        });
    }

    fn problems(&mut self, ui: &mut Ui, act: &mut Option<Action>) {
        let t = self.theme;
        if self.problems.is_empty() {
            ui.label(RichText::new(tr("Keine Probleme gefunden")).color(t.dim));
        }
        let n = self.problems.iter().filter(|p| !p.fixes.is_empty()).count();
        if n > 0 && link(ui, ic::WRENCH, &format!("{} ({n})", tr("Alle beheben")), &t).on_hover_text(tr("Setzt alle Korrekturen ein. Was danach nicht mehr kompiliert, nimmt Syntax zurück.")).clicked() {
            *act = Some(Action::FixAll);
        }
        let dateien: HashMap<&str, usize> = self.files.iter().enumerate().map(|(i, f)| (f.path.as_str(), i)).collect();
        for (idx, p) in self.problems.iter().enumerate() {
            // Datei gelöscht oder umbenannt? Dann Problem überspringen
            let Some(&file) = dateien.get(p.path.as_str()) else { continue };
            let (icon, col) = if p.is_error { (ic::X_CIRCLE, t.red) } else { (ic::WARNING, t.yellow) };
            let (r, resp) = list_row(ui, 24.0, false, &t);
            if !ui.is_rect_visible(r) {
                continue; // tausende Warnungen: nur setzen und übersetzen, was man sieht
            }
            row_text(ui, r, 4.0, icon, 15.0, col);
            let m = row_text(ui, r, 26.0, &meldung(&p.msg), 13.0, t.fg);
            let place = format!("{}  {} {}", p.path, tr("Zeile"), p.line + 1);
            row_text(ui, r, m.right() - r.left() + 12.0, &place, 12.0, t.dim);
            let resp = resp.on_hover_ui(|ui| problem_tip(ui, p, &t));
            if !p.fixes.is_empty() {
                let br = Rect::from_min_size(pos2(r.right() - 84.0, r.top() + 2.0), vec2(78.0, 20.0));
                let mut bui = ui.new_child(UiBuilder::new().max_rect(br).id_salt(("fix", idx)));
                if link(&mut bui, ic::WRENCH, "Beheben", &t).on_hover_text(meldung(&p.fixes[0].label)).clicked() {
                    *act = Some(Action::FixProblem(idx));
                    continue;
                }
            }
            if resp.clicked() {
                *act = Some(Action::OpenFile(file, Some(p.line)));
            }
        }
    }

    fn terminal(&mut self, ui: &mut Ui) {
        let t = self.theme;
        ui.spacing_mut().item_spacing.y = 2.0;
        for l in self.term_lines.iter().chain(self.term_offen.iter().filter(|z| !z.is_empty())) {
            let col = if l.starts_with('$') { t.strong } else { t.fg };
            ui.add(egui::Label::new(RichText::new(l).monospace().color(col)).wrap().selectable(true));
        }
        ui.horizontal(|ui| {
            let laeuft = self.term_pid.is_some();
            ui.label(RichText::new(if laeuft { ">" } else { "$" }).monospace().color(t.green));
            let edit = TextEdit::singleline(&mut self.term_input).hint_text(if laeuft { tr("Eingabe für das laufende Programm") } else { "" }).font(egui::TextStyle::Monospace);
            let resp = ui.add(edit.frame(Frame::NONE).margin(Margin::ZERO).desired_width(f32::INFINITY));
            if std::mem::take(&mut self.term_focus) {
                resp.request_focus();
            }
            if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                let cmd = std::mem::take(&mut self.term_input);
                if laeuft {
                    self.term_eingabe(&cmd);
                } else {
                    self.run_terminal(&cmd);
                }
                resp.request_focus();
                resp.scroll_to_me(None);
            }
        });
    }
}

//  Editor 

impl App {
    fn editor_area(&mut self, root: &mut Ui, act: &mut Option<Action>) {
        let t = self.theme;
        egui::CentralPanel::default().frame(Frame::new().fill(t.editor)).show(root, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            if self.settings {
                self.settings_page(ui, act);
                return;
            }
            if self.active.is_some() {
                self.tab_bar(ui, act);
            }
            // Tab kann gerade geschlossen worden sein
            let Some(active) = self.active else {
                self.welcome(ui, act);
                return;
            };
            ui.horizontal(|ui| {
                ui.set_height(24.0);
                ui.add_space(16.0);
                let crumbs = self.files[active].path.replace('/', &format!("  {}  ", ic::CARET_RIGHT));
                ui.label(RichText::new(crumbs).size(12.5).color(t.dim));
            });
            let editor = ui.available_rect_before_wrap();
            self.code(ui, active);
            self.find_bar(ui, editor, active);
        });
    }

    /// Suchleiste oben rechts im Editor (Strg+F): sucht in der offenen Datei, Enter springt weiter.
    fn find_bar(&mut self, ui: &mut Ui, editor: Rect, active: usize) {
        if self.find.is_some() && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.find = None;
        }
        let Some(mut query) = self.find.take() else { return };
        let query = &mut query;
        let t = self.theme;
        let mut close = false;
        let mut step = 0;
        let [case, word, regex] = self.find_opts;
        match backend::find_matches(&self.files[active].text, query, case, word, regex) {
            Ok(hits) => (self.find_hits, self.find_err) = (hits, false),
            Err(()) => (self.find_hits, self.find_err) = (Vec::new(), true),
        }
        let n = self.find_hits.len();
        let key = (query.clone(), self.find_opts);
        if key != self.find_last {
            // Neue Suche: zum ersten Treffer springen
            self.find_last = key;
            self.find_cur = 0;
            self.select_to = self.find_hits.first().cloned();
        }
        self.find_cur = self.find_cur.min(n.saturating_sub(1));
        let (label, label_col) = match n {
            _ if self.find_err => (tr("Ungültig").to_owned(), t.red),
            0 if query.is_empty() => (String::new(), t.fg),
            0 => (tr("Keine Ergebnisse").to_owned(), t.red),
            _ => (format!("{} {} {n}", self.find_cur + 1, tr("von")), t.fg),
        };
        let w = 440.0;
        let x = (editor.right() - w - 20.0).max(editor.left() + 4.0);
        let r = Rect::from_min_size(pos2(x, editor.top() + 2.0), vec2(w, 36.0));
        ui.scope_builder(UiBuilder::new().max_rect(r), |ui| {
            Frame::popup(ui.style()).inner_margin(Margin::symmetric(4, 4)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let s = vec2(24.0, 24.0);
                    icon_button(ui, ic::CARET_RIGHT, 14.0, vec2(18.0, 24.0), "Ersetzen umschalten", &t, None);

                    // Eingabefeld mit Rahmen, die Schalter Aa / ab / .* sitzen rechts darin
                    let (field, _) = ui.allocate_exact_size(vec2(240.0, 24.0), Sense::hover());
                    let bg = ui.painter().add(Shape::Noop); // Hintergrund kommt unter den Text
                    let opts_w = 3.0 * 22.0 + 2.0;
                    let text_r = Rect::from_min_max(field.min + vec2(6.0, 0.0), pos2(field.right() - opts_w, field.bottom()));
                    let edit = TextEdit::singleline(query)
                        .hint_text(tr("Suchen (⇅ für Verlauf)"))
                        .frame(Frame::NONE)
                        .margin(Margin::ZERO);
                    let resp = ui.put(text_r, edit);
                    if std::mem::take(&mut self.find_focus) {
                        resp.request_focus();
                    }
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        step = if ui.input(|i| i.modifiers.shift) { -1 } else { 1 };
                        resp.request_focus();
                    }
                    let border = if resp.has_focus() { t.accent } else { t.border };
                    let rect = egui::epaint::RectShape::new(field, 3.0, t.input, Stroke::new(1.0, border), egui::StrokeKind::Inside);
                    ui.painter().set(bg, rect);

                    let p = ui.painter().clone();
                    let opts = [
                        ("Aa", "Groß-/Kleinschreibung beachten (Alt+C)"),
                        ("ab", "Nur ganzes Wort suchen (Alt+W)"),
                        (".*", "Regulären Ausdruck verwenden (Alt+R)"),
                    ];
                    for (k, (label, tip)) in opts.into_iter().enumerate() {
                        let r = Rect::from_min_size(pos2(field.right() - opts_w + k as f32 * 22.0, field.top() + 2.0), vec2(20.0, 20.0));
                        let resp = ui.interact(r, Id::unique(("find_opt", k)), Sense::click()).on_hover_text(tr(tip));
                        let on = &mut self.find_opts[k];
                        if resp.clicked() {
                            *on ^= true;
                        }
                        if *on {
                            p.rect(r, 3.0, t.selection, Stroke::new(1.0, t.accent), egui::StrokeKind::Inside);
                        } else if resp.hovered() {
                            p.rect_filled(r, 3.0, t.hover);
                        }
                        let col = if *on { t.strong } else { t.fg };
                        let g = p.text(r.center(), Align2::CENTER_CENTER, label, FontId::proportional(12.5), col);
                        if k == 1 {
                            p.hline(g.x_range(), g.bottom(), Stroke::new(1.0, col));
                        }
                    }

                    ui.add_space(8.0);
                    ui.add_sized(vec2(96.0, 24.0), egui::Label::new(RichText::new(label).size(12.5).color(label_col)));
                    // Ausgegraut, solange es keine Treffer gibt
                    ui.add_enabled_ui(n > 0, |ui| {
                        if icon_button(ui, ic::ARROW_UP, 16.0, s, "Vorheriger Treffer (Umschalt+Enter)", &t, None).clicked() {
                            step = -1;
                        }
                        if icon_button(ui, ic::ARROW_DOWN, 16.0, s, "Nächster Treffer (Enter)", &t, None).clicked() {
                            step = 1;
                        }
                    });
                    icon_button(ui, ic::TEXT_ALIGN_JUSTIFY, 16.0, s, "In Auswahl suchen (Alt+L)", &t, None);
                    close = icon_button(ui, ic::X, 16.0, s, "Schließen (Esc)", &t, None).clicked();
                });
            });
        });
        if step != 0 && n > 0 {
            self.find_cur = (self.find_cur as i64 + step).rem_euclid(n as i64) as usize;
            self.select_to = Some(self.find_hits[self.find_cur].clone());
        }
        self.find = if close { None } else { Some(std::mem::take(query)) };
    }

    /// Liest git user.name/-email einmal beim Öffnen der Einstellungen.
    fn load_git_identity(&mut self) {
        let dir = self.root.clone().unwrap_or_else(|| PathBuf::from("."));
        let get = |k: &str| backend::git(&dir, &["config", "--global", k]).map(|s| s.trim().to_owned()).unwrap_or_default();
        self.git_name = get("user.name");
        self.git_email = get("user.email");
        self.remote_url = match &self.root {
            Some(r) if self.git_ok => backend::git(r, &["remote", "get-url", "origin"]).map(|s| s.trim().to_owned()).unwrap_or_default(),
            _ => String::new(),
        };
    }

    fn settings_page(&mut self, ui: &mut Ui, act: &mut Option<Action>) {
        let t = self.theme;
        let mut changed = false;
        if self.recording.is_none() && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.settings = false;
        }
        let full = ui.available_rect_before_wrap();
        // Linke Navigation
        let nav = Rect::from_min_size(full.min, vec2(210.0, full.height()));
        ui.painter().rect_filled(nav, 0.0, t.chrome);
        let mut nui = ui.new_child(UiBuilder::new().max_rect(nav.shrink2(vec2(12.0, 18.0))));
        nui.horizontal(|ui| {
            if icon_button(ui, ic::ARROW_LEFT, 16.0, vec2(28.0, 28.0), tr("Zurück (Esc)"), &t, None).clicked() {
                self.settings = false;
            }
            ui.label(RichText::new(tr("Einstellungen")).size(17.0).color(t.strong).strong());
        });
        nui.add_space(14.0);
        nui.spacing_mut().item_spacing.y = 2.0;
        for (tab, icon, label) in [
            (STab::Look, ic::PALETTE, "Oberfläche"),
            (STab::Analyse, ic::SPARKLE, "Analyse"),
            (STab::Keys, ic::KEYBOARD, "Tastenkürzel"),
            (STab::Language, ic::GLOBE, "Sprache"),
            (STab::Github, ic::GITHUB_LOGO, "GitHub"),
        ] {
            let on = self.settings_tab == tab;
            let (r, resp) = list_row(&mut nui, 34.0, on, &t);
            row_text(&nui, r, 10.0, icon, 16.0, if on { t.accent } else { t.dim });
            row_text(&nui, r, 36.0, tr(label), 14.0, if on { t.strong } else { t.fg });
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                self.settings_tab = tab;
                self.recording = None;
            }
        }

        let body = Rect::from_min_max(pos2(nav.right(), full.top()), full.max);
        let mut bui = ui.new_child(UiBuilder::new().max_rect(body));
        ScrollArea::vertical().id_salt(("settings", self.settings_tab as u8)).auto_shrink([false, false]).show(&mut bui, |ui| {
            Frame::new().inner_margin(Margin { left: 36, right: 36, top: 22, bottom: 40 }).show(ui, |ui| {
                ui.set_max_width(ui.available_width().min(760.0));
                match self.settings_tab {
                    STab::Look => changed |= self.settings_look(ui),
                    STab::Analyse => changed |= self.settings_analyse(ui),
                    STab::Keys => changed |= self.settings_keys(ui),
                    STab::Language => changed |= self.settings_language(ui),
                    STab::Github => self.settings_github(ui, act),
                }
            });
        });
        ui.advance_cursor_after_rect(full);

        // Neue Kombi aufnehmen: erste gedrückte Taste mit ihren Zusatztasten
        if let Some(a) = self.recording {
            let got = ui.input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::Key { key, pressed: true, modifiers, .. } => Some((*key, *modifiers)),
                    _ => None,
                })
            });
            if let Some((key, m)) = got {
                if key == Key::Escape {
                    self.recording = None;
                } else {
                    let mut mods = Modifiers::NONE;
                    for (on, flag) in [(m.command || m.ctrl, Modifiers::COMMAND), (m.shift, Modifiers::SHIFT), (m.alt, Modifiers::ALT)] {
                        if on {
                            mods = mods.plus(flag);
                        }
                    }
                    let sc = KeyboardShortcut::new(mods, key);
                    // Die Kombi gehört danach nur noch dieser Aktion
                    self.keys.retain(|(b, s)| *b != a && *s != sc);
                    self.keys.push((a, sc));
                    self.recording = None;
                    changed = true;
                }
            }
        }
        if changed {
            self.save_settings();
        }
    }

    fn page_title(ui: &mut Ui, t: &Theme, title: &str, sub: &str) {
        ui.label(RichText::new(tr(title)).size(22.0).color(t.strong).strong());
        ui.label(RichText::new(tr(sub)).size(13.0).color(t.dim));
    }

    fn settings_look(&mut self, ui: &mut Ui) -> bool {
        let t = self.theme;
        let mut changed = false;
        Self::page_title(ui, &t, "Oberfläche", "Farben und Schrift. Alles gilt sofort.");
        heading(ui, &t, "Farbschema");
        ui.spacing_mut().item_spacing = vec2(10.0, 10.0);
        ui.horizontal_wrapped(|ui| {
            for spec in THEMES {
                let (r, resp) = ui.allocate_exact_size(vec2(140.0, 88.0), Sense::click());
                let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                theme_card(ui.painter(), r, &Theme::build(spec), tr(spec.0), spec.0 == self.theme_name, resp.hovered(), &t);
                if resp.clicked() {
                    self.set_theme(ui.ctx(), spec.0);
                    changed = true;
                }
            }
        });
        heading(ui, &t, "Schrift");
        let mut fonts_changed = false;
        card(ui, &t, |ui| {
            setting_row(ui, &t, "Schriftgröße", "Größe im Code (Strg + Mausrad geht auch)", |ui| {
                changed |= ui.add(egui::Slider::new(&mut self.font_size, 8.0..=32.0).step_by(1.0).suffix(" px")).changed();
            });
            for (title, sub, list, value, id) in [
                ("Code-Schrift", "Für den Editor", CODE_FONTS, &mut self.code_font, "codefont"),
                ("Oberflächen-Schrift", "Für Menüs und Texte", UI_FONTS, &mut self.ui_font, "uifont"),
            ] {
                setting_row(ui, &t, title, sub, |ui| {
                    egui::ComboBox::from_id_salt(id).width(190.0).selected_text(value.as_str()).show_ui(ui, |ui| {
                        for &(name, file) in list {
                            let ok = file.is_empty() || font_file(file).exists();
                            if ui.add_enabled(ok, egui::Button::selectable(*value == name, name)).clicked() {
                                *value = name.to_owned();
                                fonts_changed = true;
                            }
                        }
                    });
                });
            }
        });
        if fonts_changed {
            apply_fonts(ui.ctx(), &self.code_font, &self.ui_font);
            changed = true;
        }
        heading(ui, &t, "Ansicht");
        card(ui, &t, |ui| {
            setting_row(ui, &t, "Beim Start nach Updates suchen", "Fragt nur syntax-editor.app nach der neuesten Version", |ui| {
                changed |= toggle(ui, &mut self.update_beim_start, &t).changed();
            });
            setting_row(ui, &t, "Minimap", "Kleine Übersicht rechts neben dem Code", |ui| {
                changed |= toggle(ui, &mut self.minimap, &t).changed();
            });
        });
        changed
    }

    fn settings_analyse(&mut self, ui: &mut Ui) -> bool {
        let t = self.theme;
        let mut changed = false;
        Self::page_title(ui, &t, "Analyse", "Wie Syntax deinen Code prüft und erklärt.");
        heading(ui, &t, "Prüfen");
        card(ui, &t, |ui| {
            setting_row(ui, &t, "Clippy zusätzlich nutzen", "Syntax prüft den Stil schon selbst. Mit Clippy (falls installiert) kommen noch viele Regeln dazu", |ui| {
                if toggle(ui, &mut self.clippy, &t).changed() {
                    changed = true;
                    self.check_again = true;
                }
            });
            setting_row(ui, &t, "Beim Speichern formatieren", "Wie cargo fmt, mit den Regeln aus deiner rustfmt.toml", |ui| {
                changed |= toggle(ui, &mut self.format_beim_speichern, &t).changed();
            });
            setting_row(ui, &t, "Erklär-Hinweise im Code", "Graue Erklärung hinter der Zeile, nie in der Datei", |ui| {
                changed |= toggle(ui, &mut self.explain, &t).changed();
            });
        });
        heading(ui, &t, "Rust-Datenbank");
        card(ui, &t, |ui| {
            ui.add_space(10.0);
            ui.label(RichText::new(tr("Ordner mit methoden.json und syntax.json")).color(t.strong));
            ui.horizontal(|ui| {
                let r = ui.add(TextEdit::singleline(&mut self.db_dir).desired_width(ui.available_width() - 110.0).margin(Margin::symmetric(8, 5)));
                if ui.button(tr("Neu laden")).clicked() || (r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))) {
                    self.wissen = None;
                    changed = true;
                }
            });
            self.ensure_wissen();
            let (text, col) = match &self.wissen {
                Some(Ok(w)) => (format!("{} {} {}{}", ic::CHECK_CIRCLE, w.methoden, tr("Funktionen geladen"), if w.eingebaut { tr(" (in Syntax eingebaut)") } else { "" }), t.fg),
                Some(Err(e)) => (format!("{} {e}", ic::WARNING), t.red),
                None => (String::new(), t.dim),
            };
            ui.label(RichText::new(text).size(12.5).color(col));
            ui.label(RichText::new(tr("Später kommt die Datenbank von api.syntax-editor.app.")).size(12.0).color(t.dim));
            ui.add_space(10.0);
        });
        changed
    }

    fn settings_keys(&mut self, ui: &mut Ui) -> bool {
        let t = self.theme;
        let mut changed = false;
        Self::page_title(ui, &t, "Tastenkürzel", "Klick auf ein Kürzel und drück die neue Kombi. Esc bricht ab.");
        ui.add_space(12.0);
        card(ui, &t, |ui| {
            ui.add_space(6.0);
            ui.spacing_mut().item_spacing.y = 2.0;
            for &(label, a) in COMMANDS {
                let (r, resp) = list_row(ui, 36.0, self.recording == Some(a), &t);
                row_text(ui, r, 8.0, tr(label), 13.5, t.fg);
                let text = if self.recording == Some(a) {
                    tr("Drück eine Taste …").to_owned()
                } else {
                    Some(self.key_hint(a)).filter(|k| !k.is_empty()).unwrap_or_else(|| "–".into())
                };
                let g = ui.painter().layout_no_wrap(text, FontId::monospace(12.5), t.strong);
                let chip = Rect::from_min_size(pos2(r.right() - 44.0 - g.size().x - 16.0, r.center().y - 12.0), vec2(g.size().x + 16.0, 24.0));
                ui.painter().rect_filled(chip, 6.0, if self.recording == Some(a) { t.selection } else { t.input });
                ui.painter().galley(chip.center() - g.size() / 2.0, g, t.strong);
                let xr = Rect::from_center_size(r.right_center() - vec2(20.0, 0.0), vec2(24.0, 24.0));
                let mut xui = ui.new_child(UiBuilder::new().max_rect(xr).id_salt(("unbind", label)));
                let has = self.keys.iter().any(|(b, _)| *b == a);
                if has && icon_button(&mut xui, ic::X, 13.0, xr.size(), tr("Kürzel entfernen"), &t, None).clicked() {
                    self.keys.retain(|(b, _)| *b != a);
                    changed = true;
                } else if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    self.recording = Some(a);
                }
            }
            ui.add_space(6.0);
        });
        ui.add_space(10.0);
        if link(ui, ic::ARROW_COUNTER_CLOCKWISE, "Alle Tastenkürzel zurücksetzen", &t).clicked() {
            self.keys = default_keys();
            self.recording = None;
            changed = true;
        }
        changed
    }

    fn settings_language(&mut self, ui: &mut Ui) -> bool {
        let t = self.theme;
        let mut changed = false;
        Self::page_title(ui, &t, "Sprache", "Sprache der Oberfläche und der Fehlermeldungen.");
        ui.add_space(12.0);
        card(ui, &t, |ui| {
            for (en, name, sub) in [(false, "Deutsch", "Fehlermeldungen werden ins Deutsche übersetzt"), (true, "English", "Original Rust messages")] {
                setting_row(ui, &t, name, sub, |ui| {
                    if ui.radio(english() == en, "").clicked() && english() != en {
                        ENGLISH.store(en, std::sync::atomic::Ordering::Relaxed);
                        self.ensure_wissen();
                        changed = true;
                    }
                });
            }
        });
        changed
    }

    fn settings_github(&mut self, ui: &mut Ui, act: &mut Option<Action>) {
        let t = self.theme;
        Self::page_title(ui, &t, "GitHub", "Anmelden und pushen. Syntax speichert kein Passwort.");
        heading(ui, &t, "Anmelden");
        card(ui, &t, |ui| {
            setting_row(ui, &t, "Mit GitHub anmelden", "Öffnet den Browser. Die Anmeldung bewahrt Windows sicher auf (Git Credential Manager).", |ui| {
                if ui.button(format!("{}  {}", ic::GITHUB_LOGO, tr("Anmelden"))).clicked() {
                    self.panel = true;
                    self.panel_tab = PanelTab::Terminal;
                    self.run_terminal("git credential-manager github login");
                }
            });
        });
        heading(ui, &t, "Dein Name in Commits");
        card(ui, &t, |ui| {
            ui.add_space(10.0);
            for (label, value) in [("Name", &mut self.git_name), ("E-Mail", &mut self.git_email)] {
                ui.label(RichText::new(tr(label)).color(t.strong));
                ui.add(TextEdit::singleline(value).desired_width(f32::INFINITY).margin(Margin::symmetric(8, 5)));
            }
            ui.add_space(4.0);
            if ui.button(tr("Speichern")).clicked() {
                let dir = self.root.clone().unwrap_or_else(|| PathBuf::from("."));
                let res = backend::git(&dir, &["config", "--global", "user.name", self.git_name.trim()])
                    .and_then(|_| backend::git(&dir, &["config", "--global", "user.email", self.git_email.trim()]));
                let msg = match res {
                    Ok(_) => tr("Gespeichert").to_owned(),
                    Err(e) => e,
                };
                self.notify(ui.ctx(), &msg);
            }
            ui.add_space(10.0);
        });
        heading(ui, &t, "Dieses Projekt");
        card(ui, &t, |ui| {
            ui.add_space(10.0);
            match (&self.root, self.git_ok) {
                (None, _) => {
                    ui.label(RichText::new(tr("Öffne zuerst einen Ordner.")).color(t.dim));
                }
                (Some(root), false) => {
                    let root = root.clone();
                    ui.label(RichText::new(tr("Der Ordner ist noch kein Git-Repository.")).color(t.fg));
                    if ui.button(tr("Git-Repository anlegen")).clicked() {
                        if let Err(e) = backend::git(&root, &["init"]) {
                            self.notify(ui.ctx(), &e);
                        }
                        self.refresh_git();
                    }
                }
                (Some(root), true) => {
                    let root = root.clone();
                    ui.label(RichText::new(tr("GitHub-Adresse (origin)")).color(t.strong));
                    ui.add(TextEdit::singleline(&mut self.remote_url).hint_text("https://github.com/name/projekt.git").desired_width(f32::INFINITY).margin(Margin::symmetric(8, 5)));
                    ui.horizontal(|ui| {
                        if ui.button(tr("Adresse speichern")).clicked() {
                            let url = self.remote_url.trim();
                            let res = backend::git(&root, &["remote", "set-url", "origin", url]).or_else(|_| backend::git(&root, &["remote", "add", "origin", url]));
                            let msg = res.map(|_| tr("Gespeichert").to_owned()).unwrap_or_else(|e| e);
                            self.notify(ui.ctx(), &msg);
                        }
                        if ui.button(format!("{}  Push", ic::ARROW_UP)).clicked() {
                            *act = Some(Action::GitPush);
                        }
                        if ui.button(format!("{}  Pull", ic::ARROW_DOWN)).clicked() {
                            *act = Some(Action::GitPull);
                        }
                    });
                }
            }
            ui.add_space(10.0);
        });
    }

    fn welcome(&self, ui: &mut Ui, act: &mut Option<Action>) {
        let t = self.theme;
        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() / 2.0 - 140.0).max(10.0));
            let (r, _) = ui.allocate_exact_size(vec2(96.0, 96.0), Sense::hover());
            paint_logo(ui.painter(), r, &t);
            ui.add_space(8.0);
            ui.label(RichText::new(APP_NAME).size(30.0).color(t.strong));
            ui.add_space(18.0);
            for (label, a) in [
                ("Alle Befehle anzeigen", Action::Commands),
                ("Zu Datei wechseln", Action::QuickOpen),
                ("Neue Datei", Action::NewFile),
                ("Einstellungen", Action::OpenSettings),
            ] {
                let key = self.key_hint(a);
                let (r, resp) = ui.allocate_exact_size(vec2(330.0, 28.0), Sense::click());
                if resp.hovered() {
                    ui.painter().rect_filled(r, 4.0, t.hover);
                }
                row_text(ui, r, 10.0, tr(label), 13.5, t.fg);
                let kp = r.right_center() - vec2(10.0, 0.0);
                ui.painter().text(kp, Align2::RIGHT_CENTER, &key, FontId::proportional(12.5), t.dim);
                if resp.clicked() {
                    *act = Some(a);
                }
            }
        });
    }

    fn tab_bar(&mut self, ui: &mut Ui, act: &mut Option<Action>) {
        let t = self.theme;
        let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::hover());
        ui.painter().rect_filled(bar, 0.0, t.editor);
        let run = bar.with_min_x(bar.right() - 72.0);
        let mut run_ui = ui.new_child(UiBuilder::new().max_rect(run).layout(Layout::left_to_right(Align::Center)));
        if icon_button(&mut run_ui, ic::PLAY, 16.0, vec2(30.0, 26.0), &format!("{} (F5)", tr("Starten")), &t, None).clicked() {
            *act = Some(Action::Run);
        }
        if icon_button(&mut run_ui, ic::FLASK, 16.0, vec2(30.0, 26.0), &format!("{} (F6)", tr("Tests starten")), &t, None).clicked() {
            *act = Some(Action::Test);
        }
        let tabs_rect = bar.with_max_x(run.left());
        let mut tabs_ui = ui.new_child(UiBuilder::new().max_rect(tabs_rect).layout(Layout::left_to_right(Align::Min)));
        tabs_ui.set_clip_rect(tabs_rect.intersect(ui.clip_rect()));
        let mut close = None;
        let scroll = ScrollArea::horizontal()
            .id_salt("tabs")
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
        scroll.show(&mut tabs_ui, |ui| {
            ui.horizontal(|ui| {
                for &i in &self.tabs {
                    let f = &self.files[i];
                    let on = self.active == Some(i);
                    let col = if on { t.strong } else { t.dim };
                    let g = ui.painter().layout_no_wrap(f.name().to_owned(), FontId::proportional(13.5), col);
                    let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 72.0, 36.0), Sense::click());
                    let p = ui.painter();
                    if on {
                        p.rect_filled(r.shrink2(vec2(2.0, 4.0)), 8.0, t.selected);
                    } else if resp.hovered() {
                        p.rect_filled(r.shrink2(vec2(2.0, 4.0)), 8.0, t.hover);
                    }
                    let (icon, icol) = file_icon(f.name(), &t);
                    row_text(ui, r, 12.0, &icon, 16.0, icol);
                    ui.painter().galley(pos2(r.left() + 34.0, r.center().y - g.size().y / 2.0), g, col);
                    // Punkt = ungespeichert, beim Hovern wird daraus ein X
                    let xr = Rect::from_center_size(r.right_center() - vec2(18.0, 0.0), vec2(20.0, 20.0));
                    let x = ui.interact(xr, Id::unique(("close_tab", i)), Sense::click());
                    if x.hovered() {
                        ui.painter().rect_filled(xr, 4.0, t.selected);
                    }
                    if f.dirty() && !x.hovered() {
                        ui.painter().circle_filled(xr.center(), 4.0, t.fg);
                    } else if on || resp.contains_pointer() {
                        let c = xr.center();
                        ui.painter().text(c, Align2::CENTER_CENTER, ic::X, FontId::proportional(13.0), t.fg);
                    }
                    if x.clicked() || resp.middle_clicked() {
                        close = Some(i);
                    } else if resp.clicked() {
                        *act = Some(Action::OpenFile(i, None));
                    }
                }
            });
        });
        if let Some(i) = close {
            self.close(i);
        }
    }

    fn code(&mut self, ui: &mut Ui, active: usize) {
        let t = self.theme;
        let font = FontId::monospace(self.font_size);
        // Abstand zweier Zeilen im fertigen Text: `row_height` ist nicht auf ganze Pixel gerundet und läge weit unten daneben
        let (row_h, char_w) = ui.fonts_mut(|f| (f.layout_no_wrap("0\n0".into(), font.clone(), t.fg).rows[1].pos.y, f.glyph_width(&font, '0')));
        let area = ui.available_rect_before_wrap();
        let lines = self.files[active].text.split('\n').count();
        let gutter_w = char_w * lines.to_string().len().max(3) as f32 + 34.0;
        let map_w = if self.minimap && area.width() > 420.0 { 96.0 } else { 0.0 };
        let gutter = area.with_max_x(area.left() + gutter_w);
        let code = Rect::from_min_max(pos2(gutter.right(), area.top()), pos2(area.right() - map_w, area.bottom()));
        let map = area.with_min_x(code.right());

        let id = Id::unique(("code", &self.files[active].path));
        if let Some(line) = self.jump_to.take() {
            let text = &self.files[active].text;
            let chars: usize = text.split('\n').take(line).map(|l| l.chars().count() + 1).sum();
            set_cursor(ui.ctx(), id, chars);
            ui.memory_mut(|m| m.request_focus(id));
            self.scroll_to = Some((line as f32 * row_h - code.height() / 3.0).max(0.0));
        }

        if let Some(r) = self.select_to.take() {
            let text = &self.files[active].text;
            if r.end <= text.len() {
                let (a, b) = (text[..r.start].chars().count(), text[..r.end].chars().count());
                let mut st = egui::text_edit::TextEditState::load(ui.ctx(), id).unwrap_or_default();
                let (ca, cb) = (egui::text::CCursor::new(a), egui::text::CCursor::new(b));
                st.cursor.set_char_range(Some(egui::text::CCursorRange::two(ca, cb)));
                st.store(ui.ctx(), id);
                let line = text[..r.start].matches('\n').count();
                self.scroll_to = Some((line as f32 * row_h - code.height() / 3.0).max(0.0));
            }
        }
        // Treffer der Suchleiste als Zeichen-Bereiche (der Editor zählt Zeichen, nicht Bytes)
        let mut marks = Vec::new();
        if self.find.is_some() {
            let text = &self.files[active].text;
            let (mut byte, mut ch) = (0, 0);
            for (k, h) in self.find_hits.iter().take(2000).enumerate() {
                ch += text[byte..h.start].chars().count();
                let len = text[h.start..h.end].chars().count();
                marks.push((ch, ch + len, k == self.find_cur));
                (byte, ch) = (h.end, ch + len);
            }
        }
        if !self.settings {
            self.ensure_wissen(); // für Hinweise und Autovervollständigung
        }
        // Fehler/Warnungen dieser Datei: (Zeichen am Zeilenanfang, Zeilenlänge, Problem)
        let plugin = self.active_plugin();
        let rust = language(self.files[active].name()) == "Rust"; // das Rust-Wissen gilt nur für Rust
        let path = &self.files[active].path;
        let mut errs: Vec<(usize, usize, &Problem)> = Vec::new();
        let mut err_lines = HashMap::new();
        let mut cont: Vec<(usize, bool)> = Vec::new(); // Folgezeilen mehrzeiliger Fehler: (Zeichen am Zeilenanfang, Fehler?)
        let mut hints: Vec<(usize, usize, String)> = Vec::new(); // (Zeile, Zeichen am Zeilenende, Text)
        {
            let starts: Vec<(usize, usize)> = self.files[active]
                .text
                .split('\n')
                .scan(0, |at, l| {
                    let n = l.chars().count();
                    let s = *at;
                    *at += n + 1;
                    Some((s, n))
                })
                .collect();
            if self.explain && !self.settings && rust {
                if let Some(Ok(w)) = &self.wissen {
                    let (a, b) = self.sel_lines;
                    let ort = self.root.as_deref().map(|r| (r, self.files[active].path.as_str()));
                    for (n, l) in self.files[active].text.split('\n').enumerate().skip(a).take((b - a + 1).min(60)) {
                        let hs = w.zeile_in(l, &self.files[active].text, ort);
                        if !hs.is_empty() {
                            let text: Vec<&str> = hs.iter().take(3).map(|h| h.text.as_str()).collect();
                            if let Some(&(s, len)) = starts.get(n) {
                                hints.push((n, s + len, text.join("  ·  ")));
                            }
                        }
                    }
                }
            }
            // Fehler zuletzt, damit sie über Warnungen gemalt werden
            // Fehler zuerst: sie stehen vorne in der Zeile und geben die Farbe vor
            for p in self.problems.iter().filter(|p| &p.path == path && p.is_error).chain(self.problems.iter().filter(|p| &p.path == path && !p.is_error)) {
                if let Some(&(s, n)) = starts.get(p.line) {
                    errs.push((s, n, p));
                    err_lines.insert(p.line, p.is_error);
                }
                // Fehler über mehrere Zeilen: Folgezeilen auch einfärben
                for l in p.line + 1..=p.end.min(p.line + 200) {
                    if let Some(&(s, _)) = starts.get(l) {
                        cont.push((s, p.is_error));
                        err_lines.entry(l).or_insert(p.is_error);
                    }
                }
            }
        }

        let name = self.files[active].name().to_owned();
        let mut child = ui.new_child(UiBuilder::new().max_rect(code));
        child.set_clip_rect(code.intersect(ui.clip_rect()));
        let mut scroll = ScrollArea::both().id_salt(("scroll", id)).auto_shrink([false, false]);
        if let Some(y) = self.scroll_to.take() {
            scroll = scroll.vertical_scroll_offset(y);
        }
        // Autovervollständigung: war die Liste offen, gehören Pfeile/Enter/Tab/Esc ihr statt dem Text
        let mut comp_key = None;
        if self.complete_open && ui.memory(|m| m.has_focus(id)) {
            ui.input_mut(|i| {
                for (k, a) in [(Key::ArrowDown, 1), (Key::ArrowUp, 2), (Key::Enter, 3), (Key::Tab, 3), (Key::Escape, 4)] {
                    if i.consume_key(Modifiers::NONE, k) {
                        comp_key = Some(a);
                    }
                }
            });
        }
        // Maus in die Liste gedrückt: gleich hier einsetzen, beim Drücken verliert der Editor sonst den Fokus und die Liste ist weg
        #[cfg(neu)]
        if let Some(p) = ui.input(|i| i.pointer.press_origin().filter(|_| i.pointer.primary_pressed())) {
            let name = self.complete_rows.iter().find(|(r, _)| r.contains(p)).map(|(_, n)| n.clone());
            let cursor = egui::text_edit::TextEditState::load(ui.ctx(), id).and_then(|st| st.cursor.char_range()).map(|r| r.primary.index.0);
            if let (Some((name, methode)), Some(c)) = (name, cursor) {
                let text = &mut self.files[active].text;
                set_cursor(ui.ctx(), id, neu::vorschlag_einsetzen(text, c, &name, methode));
                self.complete_rows.clear();
                ui.memory_mut(|m| m.request_focus(id));
                ui.ctx().request_repaint();
            }
        }
        // Klammern und Anführungszeichen automatisch schließen: Eingaben abfangen, bevor das Textfeld sie sieht
        #[cfg(neu)]
        if ui.memory(|m| m.has_focus(id)) {
            if let Some(r) = egui::text_edit::TextEditState::load(ui.ctx(), id).and_then(|st| st.cursor.char_range()) {
                let (mut a, mut b) = (r.primary.index.0.min(r.secondary.index.0), r.primary.index.0.max(r.secondary.index.0));
                let mut neu_cursor = None;
                let text = &mut self.files[active].text;
                ui.input_mut(|i| {
                    i.events.retain(|e| {
                        let c = match e {
                            egui::Event::Text(t) => neu::tippen(text, a, b, t),
                            egui::Event::Key { key: Key::Backspace, pressed: true, modifiers, .. } if modifiers.is_none() && a == b => neu::rueckschritt(text, a),
                            egui::Event::Key { key: Key::Enter, pressed: true, modifiers, .. } if modifiers.is_none() => plugin.as_deref().map(|s| plugins::enter(s, text, a, b)),
                            egui::Event::Key { key: Key::Tab, pressed: true, modifiers, .. } if modifiers.is_none() && a == b && plugin.is_some() => Some(plugins::tab(text, a)),
                            _ => None,
                        };
                        let Some(c) = c else { return true };
                        (a, b, neu_cursor) = (c, c, Some(c));
                        false
                    });
                });
                if let Some(c) = neu_cursor {
                    set_cursor(ui.ctx(), id, c);
                }
            }
        }
        let dirty = self.files[active].text != self.files[active].saved;
        #[cfg(neu)]
        let typ_quelle = self.root.clone().filter(|_| self.files[active].path.ends_with(".rs")).map(|r| (r, self.files[active].path.clone()));
        let wissen = match &self.wissen {
            Some(Ok(w)) if rust => Some(w),
            _ => None,
        };
        let problems = &self.problems;
        let fix_req = &mut self.fix_req;
        let (comp_sel, comp_open, comp_skip) = (&mut self.complete_sel, &mut self.complete_open, &mut self.complete_skip);
        let mut popup: Option<(Pos2, Vec<Vorschlag>)> = None;
        let text = &mut self.files[active].text;
        let cursor = &mut self.cursor;
        let sel = &mut self.sel_lines;
        #[cfg(neu)]
        let erklaeren = self.explain;
        let out = scroll.show(&mut child, |ui| {
            let line_bg = ui.painter().add(Shape::Noop);
            let marks_bg = ui.painter().add(Shape::Noop);
            let mut layouter = |ui: &Ui, buf: &dyn egui::TextBuffer, _wrap: f32| {
                let job = highlight(buf.as_str(), &name, &font, &t);
                ui.fonts_mut(|f| f.layout_job(job))
            };
            let o = TextEdit::multiline(text)
                .id(id)
                .code_editor()
                .font(font.clone())
                .frame(Frame::NONE)
                .margin(Margin::ZERO)
                .min_size(vec2(0.0, code.height()))
                .desired_width(f32::INFINITY)
                .layouter(&mut layouter)
                .show(ui);
            let at = |c: usize| o.galley.pos_from_cursor(egui::text::CCursor::new(c)).translate(o.galley_pos.to_vec2());
            let mut shapes = Vec::new();
            for &(a, b, current) in &marks {
                let (ra, rb) = (at(a), at(b));
                if (ra.top() - rb.top()).abs() > 1.0 {
                    continue; // Treffer über mehrere Zeilen: nur markiert, nicht hinterlegt
                }
                let fill = if current { t.accent.gamma_multiply(0.45) } else { t.selection };
                shapes.push(Shape::rect_filled(Rect::from_min_max(ra.left_top(), pos2(rb.left(), ra.bottom())), 2.0, fill));
            }
            for &(start, is_error) in &cont {
                let row = at(start);
                let line = Rect::from_min_size(pos2(code.left(), row.top()), vec2(code.width().max(o.galley.rect.width() + 400.0), row.height()));
                shapes.push(Shape::rect_filled(line, 0.0, if is_error { t.red } else { t.yellow }.gamma_multiply(0.14)));
            }
            // Fehlerzeilen: rot hinterlegt, Stelle unterschlängelt, Meldung hinten dran
            let mut weiter: HashMap<usize, f32> = HashMap::new(); // mehrere Meldungen in einer Zeile: nebeneinander
            for &(start, len, p) in &errs {
                let col = if p.is_error { t.red } else { t.yellow };
                let row = at(start);
                let line = Rect::from_min_size(pos2(code.left(), row.top()), vec2(code.width().max(o.galley.rect.width() + 400.0), row.height()));
                if !weiter.contains_key(&start) {
                    shapes.push(Shape::rect_filled(line, 0.0, col.gamma_multiply(0.14)));
                }
                let (a, b) = (start + p.cols.start.min(len), start + p.cols.end.min(len));
                let (xa, xb) = (at(a).left(), if b > a { at(b).left() } else { at(a).left() + 8.0 });
                let y = row.bottom() - 1.5;
                let wave: Vec<Pos2> = (0..=((xb - xa) / 3.0).ceil() as usize)
                    .map(|k| pos2((xa + k as f32 * 3.0).min(xb), y + if k % 2 == 0 { 1.5 } else { -1.5 }))
                    .collect();
                shapes.push(Shape::line(wave, Stroke::new(1.2, col)));
                let end = weiter.get(&start).copied().unwrap_or_else(|| at(start + len).right() + 24.0);
                let mut msg = format!("{}  {}", if p.is_error { ic::X_CIRCLE } else { ic::WARNING }, meldung(&p.msg));
                if let Some(h) = p.help.first() {
                    msg += &format!("   {}  {}", ic::LIGHTBULB, meldung(h));
                }
                let g = ui.painter().layout_no_wrap(msg, FontId::proportional(font.size * 0.92), col);
                let mut gx = end + g.size().x;
                shapes.push(Shape::galley(pos2(end, row.center().y - g.size().y / 2.0), g, col));
                if let Some(fix) = p.fixes.first() {
                    let label = format!("{}  {}", ic::WRENCH, tr("Beheben"));
                    let g = ui.painter().layout_no_wrap(label, FontId::proportional(font.size * 0.85), t.on_accent);
                    let pill = Rect::from_min_size(pos2(gx + 14.0, row.center().y - g.size().y / 2.0 - 2.0), g.size() + vec2(14.0, 4.0));
                    let resp = ui.interact(pill, Id::unique(("fix", p.line, &p.msg)), Sense::click());
                    let fill = if dirty { t.selected } else if resp.hovered() { t.accent.gamma_multiply(0.85) } else { t.accent };
                    shapes.push(Shape::rect_filled(pill, 6.0, fill));
                    gx = pill.right();
                    shapes.push(Shape::galley(pill.min + vec2(7.0, 2.0), g, t.on_accent));
                    let tip = if dirty { tr("Erst speichern, dann beheben").to_owned() } else { meldung(&fix.label) };
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip).clicked() && !dirty {
                        *fix_req = problems.iter().position(|q| std::ptr::eq(q, p));
                    }
                }
                weiter.insert(start, gx + 28.0);
                ui.interact(line, Id::unique(("problem", p.line, &p.msg)), Sense::hover()).on_hover_ui(|ui| problem_tip(ui, p, &t));
            }
            // Maus über einem Wort: kurz erklären, was es tut (nicht in Fehlerzeilen, da steht der Fehler)
            // dazu der Typ, wenn der Code-Versteher ihn sicher kennt
            #[cfg(neu)]
            if let Some(pos) = o.response.hover_pos() {
                let zeichen = o.galley.cursor_from_pos(pos - o.galley_pos).index.0;
                let ort = typ_quelle.as_ref().map(|(r, p)| (r.as_path(), p.as_str()));
                let zeile = o.galley.text().chars().take(zeichen).filter(|&z| z == '\n').count();
                let tip = erklaeren.then_some(wissen).flatten().and_then(|w| neu::wort_erklaerung(w, o.galley.text(), ort, zeichen)).map(|(_, t)| t);
                let typ = typ_quelle.as_ref().and_then(|(r, p)| neu::typ_hover(r, p, o.galley.text(), zeichen));
                let typ = typ.map(|t| if english() { t.replace("{Ganzzahl}", "{integer}").replace("{Kommazahl}", "{float}") } else { t });
                if !err_lines.contains_key(&zeile) && (tip.is_some() || typ.is_some()) {
                    Response::clone(&o.response).on_hover_ui_at_pointer(|ui| {
                        if let Some(typ) = &typ {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(tr("Typ")).size(12.0).color(t.dim));
                                ui.label(RichText::new(typ).monospace().size(13.0).color(t.accent));
                            })
                            .response
                            .on_hover_text(tr("Ohne & und &mut"));
                        }
                        if let Some(tip) = &tip {
                            ui.label(RichText::new(tip).size(13.0));
                        }
                    });
                }
            }
            // Erklär-Hinweise: nur gemalt, nie Teil vom Text
            for (n, end, text) in &hints {
                if err_lines.contains_key(n) {
                    continue; // da steht schon die Fehlermeldung
                }
                let row = at(*end);
                let g = ui.painter().layout_no_wrap(format!("{}  {text}", ic::SPARKLE), FontId::proportional(font.size * 0.88), t.dim);
                shapes.push(Shape::galley(pos2(row.right() + 28.0, row.center().y - g.size().y / 2.0), g, t.dim));
            }
            ui.painter().set(marks_bg, Shape::Vec(shapes));
            // Autovervollständigung: nach ".wort" Methoden aus der Rust-Datenbank vorschlagen
            let mut shown = false;
            if let Some(range) = o.cursor_range {
                if o.response.has_focus() && range.is_empty() {
                    let c = range.primary.index.0;
                    let b = text.char_indices().nth(c).map_or(text.len(), |(i, _)| i);
                    let before = &text[..b];
                    let s = before.char_indices().rev().take_while(|(_, ch)| ch.is_alphanumeric() || *ch == '_').last().map_or(b, |(i, _)| i);
                    let word = before[s..].to_owned();
                    if comp_skip.is_some_and(|k| k != s) {
                        *comp_skip = None;
                    }
                    let items = if *comp_skip == Some(s) {
                        Vec::new()
                    } else if let Some(p) = &plugin {
                        plugins::vorschlaege(p, text, b, 8)
                    } else if let Some(w) = wissen.filter(|_| before[..s].ends_with('.') && !word.is_empty()) {
                        #[cfg(neu)]
                        let v = neu::vorschlaege(w, text, typ_quelle.as_ref().map(|(r, p)| (r.as_path(), p.as_str())), s - 1, &word, 8);
                        #[cfg(not(neu))]
                        let v = w.vorschlaege(&word, 8).into_iter().map(|(n, t)| (n.to_owned(), t.to_owned(), true)).collect::<Vec<_>>();
                        v
                    } else {
                        Vec::new()
                    };
                    if !items.is_empty() {
                        *comp_sel = (*comp_sel).min(items.len() - 1);
                        match comp_key {
                            Some(1) => *comp_sel = (*comp_sel + 1) % items.len(),
                            Some(2) => *comp_sel = (*comp_sel + items.len() - 1) % items.len(),
                            Some(3) => {
                                let (name, _, methode) = &items[*comp_sel];
                                text.replace_range(s..b, &format!("{name}{}", if *methode { "()" } else { "" }));
                                set_cursor(ui.ctx(), id, c - word.chars().count() + name.chars().count() + usize::from(*methode));
                                ui.ctx().request_repaint();
                            }
                            Some(_) => *comp_skip = Some(s),
                            None => {}
                        }
                        if !matches!(comp_key, Some(3) | Some(4)) {
                            shown = true;
                            let pos = at(c).left_bottom() + vec2(-4.0, 4.0);
                            popup = Some((pos, items));
                        }
                    }
                }
            }
            if !shown {
                *comp_sel = 0;
            }
            *comp_open = shown;
            if let Some(range) = o.cursor_range {
                let lc = o.galley.layout_from_cursor(range.primary);
                *cursor = (lc.row + 1, lc.column.0 + 1);
                let other = o.galley.layout_from_cursor(range.secondary).row;
                *sel = (lc.row.min(other), lc.row.max(other));
                if o.response.has_focus() && range.is_empty() {
                    let y = o.galley_pos.y + o.galley.pos_from_cursor(range.primary).top();
                    let r = Rect::from_min_size(pos2(code.left(), y), vec2(code.width(), row_h));
                    ui.painter().set(line_bg, Shape::rect_filled(r, 0.0, t.line_hl));
                }
            }
            (o.galley_pos.y, o.galley.rect.height() / o.galley.rows.len() as f32)
        });
        let (text_top, row_h) = out.inner;
        if let Some((pos, items)) = popup {
            self.complete_rows = completion_popup(ui.ctx(), id, pos, &items, self.complete_sel, &t).into_iter().zip(items.iter().map(|(n, _, m)| (n.clone(), *m))).collect();
        } else {
            self.complete_rows.clear();
        }

        // Zeilennummern: nur die sichtbaren zeichnen
        let p = ui.painter().with_clip_rect(gutter);
        let first = (out.state.clamped_offset().y / row_h).floor().max(0.0) as usize;
        let count = (gutter.height() / row_h) as usize + 2;
        for n in first..(first + count).min(lines) {
            let col = match err_lines.get(&n) {
                Some(true) => t.red,
                Some(false) => t.yellow,
                None if n + 1 == self.cursor.0 => t.fg,
                None => t.dim.gamma_multiply(0.8),
            };
            let pos = pos2(gutter.right() - 18.0, text_top + n as f32 * row_h);
            p.text(pos, Align2::RIGHT_TOP, n + 1, font.clone(), col);
        }

        if map_w > 0.0 {
            self.draw_minimap(ui, map, active, out.state.clamped_offset().y, row_h, lines);
        }
    }

    fn draw_minimap(&mut self, ui: &mut Ui, map: Rect, active: usize, offset: f32, row_h: f32, lines: usize) {
        const LH: f32 = 3.0;
        let t = self.theme;
        let view_h = map.height();
        let max_off = (lines as f32 * row_h - view_h).max(0.0);
        // Lange Dateien: Minimap scrollt anteilig mit
        let overflow = (lines as f32 * LH - view_h).max(0.0);
        let shift = if max_off > 0.0 { overflow * (offset / max_off).min(1.0) } else { 0.0 };
        let p = ui.painter().with_clip_rect(map);
        let f = &self.files[active];
        let origin: Pos2 = map.min + vec2(8.0, -shift);
        let (mut x, mut y) = (0.0, 0.0);
        for (range, tok) in tokenize(&f.text, f.name()) {
            let col = t.token(tok).gamma_multiply(0.55);
            let mut start = None;
            for ch in f.text[range].chars().chain(['\0']) {
                if ch.is_whitespace() || ch == '\0' {
                    if let Some(s) = start.take() {
                        if y >= shift - LH && y <= shift + view_h {
                            let r = Rect::from_min_size(origin + vec2(s, y), vec2(x - s, 2.0));
                            p.rect_filled(r, 0.0, col);
                        }
                    }
                } else if start.is_none() {
                    start = Some(x);
                }
                match ch {
                    '\n' => (x, y) = (0.0, y + LH),
                    '\0' => {}
                    '\t' => x += 4.0,
                    _ => x += 1.0,
                }
            }
        }
        if max_off > 0.0 {
            let resp = ui.interact(map, Id::unique("minimap"), Sense::click_and_drag());
            let top = map.top() + offset / row_h * LH - shift;
            let slider = Rect::from_min_size(pos2(map.left(), top), vec2(map.width(), view_h / row_h * LH));
            let a = if resp.hovered() || resp.dragged() { 0.22 } else { 0.12 };
            p.rect_filled(slider, 0.0, t.dim.gamma_multiply(a));
            if let (true, Some(m)) = (resp.is_pointer_button_down_on(), resp.interact_pointer_pos()) {
                let line = (m.y - map.top() + shift) / LH;
                self.scroll_to = Some((line * row_h - view_h / 2.0).clamp(0.0, max_off));
                ui.ctx().request_repaint();
            }
        }
    }
}

//  Befehlspalette & Hinweise 

impl App {
    fn palette(&mut self, ctx: &egui::Context, act: &mut Option<Action>) {
        let Some(mut query) = self.palette.take() else { return };
        let t = self.theme;
        let hints: Vec<String> = COMMANDS.iter().map(|c| self.key_hint(c.1)).collect();
        let [up, down, enter, esc] = [Key::ArrowUp, Key::ArrowDown, Key::Enter, Key::Escape]
            .map(|k| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, k)));
        let mut chosen = None;
        let w = (ctx.content_rect().width() - 40.0).min(600.0);
        let area = egui::Area::new(Id::unique("palette"))
            .order(egui::Order::Foreground)
            .anchor(Align2::CENTER_TOP, vec2(0.0, 5.0));
        let area = area.show(ctx, |ui| {
            Frame::popup(ui.style()).inner_margin(6).show(ui, |ui| {
                ui.set_width(w);
                let resp = input(ui, &mut query, "Datei suchen, > für Befehle");
                if self.palette_fresh {
                    resp.request_focus();
                    set_cursor(ctx, resp.id, query.chars().count());
                }
                if resp.changed() {
                    self.palette_sel = 0;
                }
                let items: Vec<(String, String, Action)> = if let Some(q) = query.strip_prefix('>') {
                    let q = q.trim().to_lowercase();
                    let hits = COMMANDS.iter().zip(&hints).filter(|(c, _)| [c.0, tr(c.0)].iter().any(|n| n.to_lowercase().contains(&q)));
                    hits.map(|(c, h)| (tr(c.0).into(), h.clone(), c.1)).collect()
                } else {
                    let q = query.trim().to_lowercase();
                    let hits = self.files.iter().enumerate().filter(|(_, f)| f.path.to_lowercase().contains(&q));
                    hits.map(|(i, f)| (f.name().into(), f.path.clone(), Action::OpenFile(i, None))).collect()
                };
                if items.is_empty() {
                    ui.label(RichText::new(tr("Keine Treffer")).color(t.dim));
                    return;
                }
                let n = items.len();
                self.palette_sel = (self.palette_sel.min(n - 1) + down as usize + (n - 1) * up as usize) % n;
                ScrollArea::vertical().max_height(340.0).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for (k, (label, hint, a)) in items.into_iter().enumerate() {
                        let on = k == self.palette_sel;
                        let (r, resp) = list_row(ui, 26.0, on, &t);
                        row_text(ui, r, 8.0, &label, 13.5, t.fg);
                        let hp = r.right_center() - vec2(12.0, 0.0);
                        ui.painter().text(hp, Align2::RIGHT_CENTER, hint, FontId::proportional(12.0), t.dim);
                        if on && (up || down) {
                            resp.scroll_to_me(None);
                        }
                        if resp.clicked() || (on && enter) {
                            chosen = Some(a);
                        }
                    }
                });
            });
        });
        let outside = !self.palette_fresh && area.response.clicked_elsewhere();
        self.palette_fresh = false;
        if chosen.is_some() {
            *act = chosen;
        } else if !esc && !outside {
            self.palette = Some(query);
        }
    }

    fn show_toast(&mut self, ctx: &egui::Context) {
        let t = self.theme;
        let Some((msg, until)) = &self.toast else { return };
        let left = until - ctx.input(|i| i.time);
        if left <= 0.0 {
            self.toast = None;
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
        let area = egui::Area::new(Id::unique("toast")).order(egui::Order::Foreground);
        area.anchor(Align2::RIGHT_BOTTOM, vec2(-14.0, -36.0)).show(ctx, |ui| {
            Frame::popup(ui.style()).inner_margin(Margin::symmetric(14, 10)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(ic::INFO).size(17.0).color(t.accent));
                    ui.add(egui::Label::new(msg).extend());
                });
            });
        });
    }
}

//Bausteine 

fn padded(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    Frame::new().inner_margin(Margin::symmetric(12, 2)).show(ui, add);
}

fn input(ui: &mut Ui, text: &mut String, hint: &str) -> Response {
    ui.add(TextEdit::singleline(text).hint_text(tr(hint)).desired_width(f32::INFINITY).margin(Margin::symmetric(8, 5)))
}

fn set_cursor(ctx: &egui::Context, id: Id, char_index: usize) {
    let mut st = egui::text_edit::TextEditState::load(ctx, id).unwrap_or_default();
    let c = egui::text::CCursor::new(char_index);
    st.cursor.set_char_range(Some(egui::text::CCursorRange::one(c)));
    st.store(ctx, id);
}

fn primary_button(ui: &mut Ui, label: &str, enabled: bool, t: &Theme) -> Response {
    let b = egui::Button::new(RichText::new(label).color(t.on_accent))
        .fill(t.accent)
        .min_size(vec2(ui.available_width(), 28.0));
    ui.add_enabled(enabled, b)
}

fn icon_button(ui: &mut Ui, icon: &str, px: f32, size: egui::Vec2, tip: &str, t: &Theme, hover: Option<Color32>) -> Response {
    let (r, resp) = ui.allocate_exact_size(size, Sense::click());
    let mut col = t.fg;
    if resp.hovered() {
        let round = if size.x > 40.0 { 0.0 } else { 4.0 };
        ui.painter().rect_filled(r, round, hover.unwrap_or(t.selected));
        col = if hover.is_some() { Color32::WHITE } else { t.strong };
    }
    ui.painter().text(r.center(), Align2::CENTER_CENTER, icon, FontId::proportional(px), col);
    resp.on_hover_text(tr(tip))
}

fn list_row(ui: &mut Ui, h: f32, selected: bool, t: &Theme) -> (Rect, Response) {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
    if selected || resp.contains_pointer() {
        ui.painter().rect_filled(r, 0.0, if selected { t.selected } else { t.hover });
    }
    (r, resp)
}

/// Text vertikal mittig in eine Zeile malen, alles außerhalb wird abgeschnitten.
fn row_text(ui: &Ui, row: Rect, x: f32, text: &str, px: f32, col: Color32) -> Rect {
    let p = ui.painter().with_clip_rect(row.intersect(ui.clip_rect()));
    p.text(row.left_center() + vec2(x, 0.0), Align2::LEFT_CENTER, text, FontId::proportional(px), col)
}

fn change_color(kind: char, t: &Theme) -> Color32 {
    match kind {
        'U' => t.green,
        'D' => t.red,
        _ => t.yellow,
    }
}

/// Kleine Vorschau eines Farbschemas: Leiste, Seitenleiste, ein paar Codezeilen.
fn theme_card(p: &egui::Painter, r: Rect, th: &Theme, name: &str, on: bool, hover: bool, t: &Theme) {
    let shot = Rect::from_min_size(r.min, vec2(r.width(), 92.0));
    p.rect_filled(shot, 10.0, th.editor);
    let side = Rect::from_min_size(shot.min, vec2(44.0, shot.height()));
    p.rect_filled(side, CornerRadius { nw: 10, sw: 10, ne: 0, se: 0 }, th.chrome);
    for k in 0..3 {
        let y = shot.top() + 16.0 + k as f32 * 14.0;
        p.rect_filled(Rect::from_min_size(pos2(side.left() + 10.0, y), vec2(24.0, 5.0)), 2.5, if k == 0 { th.accent } else { th.dim });
    }
    let lines: [&[(f32, Color32)]; 5] = [
        &[(22.0, th.syn_keyword), (30.0, th.syn_func), (14.0, th.fg)],
        &[(16.0, th.syn_keyword), (20.0, th.fg), (34.0, th.syn_string)],
        &[(26.0, th.syn_type), (18.0, th.syn_number)],
        &[(48.0, th.syn_comment)],
        &[(10.0, th.fg)],
    ];
    for (k, line) in lines.iter().enumerate() {
        let mut x = side.right() + 14.0 + if (1..3).contains(&k) { 12.0 } else { 0.0 };
        let y = shot.top() + 14.0 + k as f32 * 14.0;
        for &(w, c) in *line {
            p.rect_filled(Rect::from_min_size(pos2(x, y), vec2(w, 6.0)), 3.0, c);
            x += w + 6.0;
        }
    }
    let ring = if on { Stroke::new(2.0, t.accent) } else if hover { Stroke::new(1.0, t.dim) } else { Stroke::new(1.0, t.border) };
    p.rect_stroke(shot, 10.0, ring, egui::StrokeKind::Outside);
    let col = if on { t.strong } else { t.fg };
    p.text(pos2(r.left() + 2.0, shot.bottom() + 16.0), Align2::LEFT_CENTER, name, FontId::proportional(13.0), col);
    if on {
        p.text(pos2(r.right() - 4.0, shot.bottom() + 16.0), Align2::RIGHT_CENTER, ic::CHECK_CIRCLE, FontId::proportional(15.0), t.accent);
    }
}

/// Ersetzt `old` als ganzes Wort überall im Text durch `new`.
#[cfg(not(neu))]
fn rename_word(text: &str, old: &str, new: &str) -> String {
    let Ok(hits) = backend::find_matches(text, old, true, true, false) else { return text.to_owned() };
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for h in hits {
        out.push_str(&text[at..h.start]);
        out.push_str(new);
        at = h.end;
    }
    out + &text[at..]
}

/// Liste der Vorschläge unter dem Cursor: Methode und was sie tut
/// Zeichnet die Vorschlagsliste; gibt zurück, wo die Zeilen stehen (zum Auswählen mit der Maus).
fn completion_popup(ctx: &egui::Context, id: Id, pos: Pos2, items: &[Vorschlag], sel: usize, t: &Theme) -> Vec<Rect> {
    let mut zeilen = Vec::new();
    egui::Area::new(id.with("vorschlaege")).fixed_pos(pos).order(egui::Order::Foreground).interactable(cfg!(neu)).show(ctx, |ui| {
        Frame::new().fill(t.popup).corner_radius(8).inner_margin(4).show(ui, |ui| {
            ui.set_width(420.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            for (k, (name, what, _)) in items.iter().enumerate() {
                let (r, resp) = ui.allocate_exact_size(vec2(420.0, 24.0), Sense::hover());
                zeilen.push(r);
                if k == sel || cfg!(neu) && resp.hovered() {
                    ui.painter().rect_filled(r, 5.0, t.selection);
                }
                let p = ui.painter().with_clip_rect(r);
                let g = p.layout_no_wrap(format!(".{name}()"), FontId::monospace(13.0), t.strong);
                let w = g.size().x;
                p.galley(pos2(r.left() + 8.0, r.center().y - g.size().y / 2.0), g, t.strong);
                p.text(pos2(r.left() + 20.0 + w, r.center().y), Align2::LEFT_CENTER, what, FontId::proportional(12.0), t.dim);
            }
            let hilfe = if cfg!(neu) { "↑↓ oder Maus wählen · Enter/Tab/Klick einsetzen · Esc schließen" } else { "↑↓ wählen · Enter/Tab einsetzen · Esc schließen" };
            ui.label(RichText::new(tr(hilfe)).size(11.0).color(t.dim));
        });
    });
    zeilen
}

/// "src/a/b.rs" -> ["src", "src/a"]: die Ordner, die im Baum offen sein müssen
fn ancestors(path: &str) -> Vec<String> {
    let parts: Vec<&str> = path.split('/').collect();
    (1..parts.len()).map(|k| parts[..k].join("/")).filter(|p| !p.is_empty()).collect()
}

/// Kippschalter statt Häkchen
fn toggle(ui: &mut Ui, on: &mut bool, t: &Theme) -> Response {
    let (r, mut resp) = ui.allocate_exact_size(vec2(36.0, 20.0), Sense::click());
    if resp.clicked() {
        *on ^= true;
        resp.mark_changed();
    }
    let k = ui.ctx().animate_bool_responsive(resp.id, *on);
    ui.painter().rect_filled(r, 10.0, if *on { t.accent } else { t.selected });
    let x = egui::lerp((r.left() + 10.0)..=(r.right() - 10.0), k);
    ui.painter().circle_filled(pos2(x, r.center().y), 7.0, if *on { t.on_accent } else { t.dim });
    resp
}

/// Eine Einstellungszeile: Titel und Erklärung links, Bedienelement rechts.
fn setting_row(ui: &mut Ui, t: &Theme, title: &str, sub: &str, add: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.set_min_height(54.0);
        ui.vertical(|ui| {
            ui.add_space(9.0);
            ui.label(RichText::new(tr(title)).size(14.0).color(t.strong));
            if !sub.is_empty() {
                ui.add(egui::Label::new(RichText::new(tr(sub)).size(12.0).color(t.dim)).wrap());
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), add);
    });
}

/// Abgerundete Fläche, die zusammengehörige Einstellungen gruppiert
fn card<R>(ui: &mut Ui, t: &Theme, add: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new().fill(t.hover).corner_radius(12).inner_margin(Margin::symmetric(18, 6)).show(ui, add).inner
}

fn heading(ui: &mut Ui, t: &Theme, text: &str) {
    ui.add_space(14.0);
    ui.label(RichText::new(tr(text)).size(13.0).color(t.dim).strong());
    ui.add_space(2.0);
}

/// Kleiner Textknopf ohne Fläche, für Aktionen in Listen
fn link(ui: &mut Ui, icon: &str, label: &str, t: &Theme) -> Response {
    let text = RichText::new(format!("{icon}  {}", tr(label))).size(13.0).color(t.accent);
    ui.add(egui::Button::new(text).frame(false)).on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Korrektur zurücknehmen? Nur wenn sie mehr Fehler gemacht hat und die Datei seitdem keiner angefasst hat.
fn zuruecknehmen(fehler_vorher: usize, fehler_jetzt: usize, text_jetzt: &str, text_nach_korrektur: &str) -> bool {
    fehler_jetzt > fehler_vorher && text_jetzt == text_nach_korrektur
}

/// Cursor nach dem Formatieren: vor demselben Zeichen wie vorher, Leerraum zählt nicht
fn gleiche_stelle(alt: &str, neu: &str, zeichen: usize) -> usize {
    let davor = alt.chars().take(zeichen).filter(|z| !z.is_whitespace()).count();
    if davor == 0 {
        return 0;
    }
    neu.chars().enumerate().filter(|(_, z)| !z.is_whitespace()).nth(davor - 1).map_or_else(|| neu.chars().count(), |(i, _)| i + 1)
}

/// Pfad aus cargo (relativ zur Cargo.toml in `dir`) umrechnen auf relativ zum geöffneten Ordner `root`.
fn relativ(dir: &Path, root: &Path, pfad: &str) -> String {
    // liegt die Datei außerhalb des geöffneten Ordners, bleibt der Pfad, wie cargo ihn meldet
    dir.join(pfad).strip_prefix(root).map_or_else(|_| pfad.to_owned(), |r| r.to_string_lossy().replace('\\', "/"))
}

/// Tooltip eines Problems: ganze Meldung plus was rustc zum Ändern vorschlägt.
fn problem_tip(ui: &mut Ui, p: &Problem, t: &Theme) {
    ui.set_max_width(520.0);
    let col = if p.is_error { t.red } else { t.yellow };
    ui.label(RichText::new(meldung(&p.msg)).color(col).strong());
    for h in &p.help {
        ui.label(format!("{}  {}", ic::LIGHTBULB, meldung(h)));
    }
}

// Logo: Sechskant-S aus zwei Linienzügen, Koordinaten aus dem Logo-Entwurf (viewBox 28..228)
const LOGO_TOP: [[f32; 2]; 4] = [[190.0, 92.0], [128.0, 56.0], [66.0, 92.0], [120.0, 123.4]];
const LOGO_BOTTOM: [[f32; 2]; 4] = [[136.0, 132.6], [190.0, 164.0], [128.0, 200.0], [66.0, 164.0]];
const LOGO_ORANGE: Color32 = hex(0xe4521b);
const LOGO_DARK: Color32 = hex(0x1b1512);
const LOGO_LIGHT: Color32 = hex(0xf7f4f1);

fn paint_logo(p: &egui::Painter, r: Rect, t: &Theme) {
    let k = r.width() / 200.0;
    let pt = |v: &[f32; 2]| r.min + vec2(v[0] - 28.0, v[1] - 28.0) * k;
    let top = if t.dark { LOGO_LIGHT } else { LOGO_DARK };
    p.add(Shape::line(LOGO_TOP.iter().map(pt).collect(), Stroke::new(34.0 * k, top)));
    p.add(Shape::line(LOGO_BOTTOM.iter().map(pt).collect(), Stroke::new(34.0 * k, LOGO_ORANGE)));
}

/// Fenster-/Taskleisten-Symbol: dunkles abgerundetes Quadrat mit dem Logo, weich gerastert.
fn app_icon(size: u32) -> egui::IconData {
    let s = size as f32;
    let k = s * 0.75 / 200.0; // Logo füllt 75 %, wie im App-Icon-Entwurf
    let map = |v: &[f32; 2]| [(v[0] - 128.0) * k + s / 2.0, (v[1] - 128.0) * k + s / 2.0];
    let dist = |line: &[[f32; 2]; 4], x: f32, y: f32| {
        line.windows(2)
            .map(|w| {
                let ([ax, ay], [bx, by]) = (map(&w[0]), map(&w[1]));
                let (dx, dy) = (bx - ax, by - ay);
                let u = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
                (x - ax - u * dx).hypot(y - ay - u * dy)
            })
            .fold(f32::MAX, f32::min)
    };
    let (half, rad) = (17.0 * k, s * 0.225);
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);
    for py in 0..size {
        for px in 0..size {
            let (x, y) = (px as f32 + 0.5, py as f32 + 0.5);
            // abgerundetes Quadrat als Abstandsfeld
            let qx = (x - s / 2.0).abs() - (s / 2.0 - rad);
            let qy = (y - s / 2.0).abs() - (s / 2.0 - rad);
            let d_box = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - rad;
            let mut c = [LOGO_DARK.r(), LOGO_DARK.g(), LOGO_DARK.b()].map(f32::from);
            for (line, col) in [(&LOGO_TOP, LOGO_LIGHT), (&LOGO_BOTTOM, LOGO_ORANGE)] {
                let a = (half - dist(line, x, y) + 0.5).clamp(0.0, 1.0);
                let col = [col.r(), col.g(), col.b()].map(f32::from);
                c = [0, 1, 2].map(|i| c[i] + (col[i] - c[i]) * a);
            }
            let alpha = (0.5 - d_box).clamp(0.0, 1.0);
            rgba.extend([c[0] as u8, c[1] as u8, c[2] as u8, (alpha * 255.0) as u8]);
        }
    }
    egui::IconData { rgba, width: size, height: size }
}

fn file_icon(name: &str, t: &Theme) -> (String, Color32) {
    if let Some(s) = plugins::fuer(name) {
        return (s.kopf.icon.clone(), s.kopf.farbe);
    }
    let (icon, farbe) = match name.rsplit('.').next().unwrap_or("") {
        "rs" => (ic::FILE_RS, hex(0xd9774a)),
        "json" => (ic::BRACKETS_CURLY, t.yellow),
        "toml" => (ic::GEAR_SIX, t.dim),
        "md" => (ic::MARKDOWN_LOGO, hex(0x4a9fd9)),
        "gitignore" => (ic::GIT_DIFF, hex(0xd9774a)),
        _ => (ic::FILE_TEXT, t.dim),
    };
    (icon.to_owned(), farbe)
}

fn language(name: &str) -> String {
    if let Some(s) = plugins::fuer(name) {
        return s.kopf.name.clone();
    }
    let name = match name.rsplit('.').next().unwrap_or("") {
        "rs" => "Rust",
        "json" => "JSON",
        "toml" => "TOML",
        "md" => "Markdown",
        _ => "Nur Text",
    };
    name.to_owned()
}

/// Ohne System-Rahmen muss man die Fensterkanten selbst ziehbar machen.
fn window_resize_edges(ctx: &egui::Context) {
    use egui::{CursorIcon as C, ResizeDirection as D};
    let (pos, pressed, down, big) = ctx.input(|i| {
        let v = i.viewport();
        let big = v.maximized.unwrap_or(false) || v.fullscreen.unwrap_or(false);
        (i.pointer.hover_pos(), i.pointer.primary_pressed(), i.pointer.primary_down(), big)
    });
    let Some(p) = pos else { return };
    if big || (down && !pressed) {
        return;
    }
    const E: f32 = 4.0;
    let r = ctx.content_rect();
    let (w, e, n, s) = (p.x < r.left() + E, p.x > r.right() - E, p.y < r.top() + E, p.y > r.bottom() - E);
    let (dir, cur) = match (n, s, w, e) {
        (true, _, true, _) => (D::NorthWest, C::ResizeNwSe),
        (true, _, _, true) => (D::NorthEast, C::ResizeNeSw),
        (_, true, true, _) => (D::SouthWest, C::ResizeNeSw),
        (_, true, _, true) => (D::SouthEast, C::ResizeNwSe),
        (true, ..) => (D::North, C::ResizeVertical),
        (_, true, ..) => (D::South, C::ResizeVertical),
        (_, _, true, _) => (D::West, C::ResizeHorizontal),
        (_, _, _, true) => (D::East, C::ResizeHorizontal),
        _ => return,
    };
    ctx.set_cursor_icon(cur);
    if pressed {
        ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
    }
}

// ───────────────────────────── Syntax-Highlighting (simpel) ─────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq)]
enum Tok {
    Plain,
    Ident,
    Keyword,
    Type,
    Func,
    Str,
    Num,
    Comment,
}

const KEYWORDS: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "else", "enum", "false", "fn", "for", "if", "impl", "in",
    "let", "loop", "match", "mod", "move", "mut", "null", "pub", "ref", "return", "self", "static", "struct", "trait",
    "true", "type", "unsafe", "use", "where", "while",
];
const PRIMITIVES: &[&str] =
    &["u8", "u16", "u32", "u64", "usize", "i8", "i16", "i32", "i64", "isize", "f32", "f64", "bool", "char", "str"];

/// Zerlegt den ganzen Text lückenlos in farbige Stücke.
fn tokenize(text: &str, name: &str) -> Vec<(Range<usize>, Tok)> {
    if let Some(s) = plugins::fuer(name) {
        return plugins::zerlegen(&s, text);
    }
    let lang = language(name);
    let mut out = Vec::new();
    if lang == "Markdown" || lang == "Nur Text" {
        let mut pos = 0;
        for line in text.split_inclusive('\n') {
            let tok = if lang == "Markdown" && line.starts_with('#') { Tok::Keyword } else { Tok::Plain };
            out.push((pos..pos + line.len(), tok));
            pos += line.len();
        }
        return out;
    }
    let mut i = 0;
    while let Some(c) = text[i..].chars().next() {
        let rest = &text[i..];
        let find = |pat: &str| rest.find(pat).unwrap_or(rest.len());
        let word_len = rest.find(|c: char| !c.is_alphanumeric() && c != '_').unwrap_or(rest.len());
        let (len, tok) = if (lang == "Rust" && rest.starts_with("//")) || (lang == "TOML" && c == '#') {
            (find("\n"), Tok::Comment)
        } else if lang == "Rust" && rest.starts_with("/*") {
            ((find("*/") + 2).min(rest.len()), Tok::Comment)
        } else if c == '"' {
            let mut esc = false;
            let end = rest.char_indices().skip(1).find(|(_, ch)| {
                let hit = *ch == '"' && !esc;
                esc = *ch == '\\' && !esc;
                hit
            });
            (end.map_or(rest.len(), |(k, _)| k + 1), Tok::Str)
        } else if c.is_ascii_digit() {
            // `1.5` ist eine Zahl, `1..=5` sind zwei
            let tail = &rest[word_len..];
            let frac = match tail.strip_prefix('.') {
                Some(d) if d.starts_with(|c: char| c.is_ascii_digit()) => {
                    1 + d.find(|c: char| !c.is_ascii_alphanumeric()).unwrap_or(d.len())
                }
                _ => 0,
            };
            (word_len + frac, Tok::Num)
        } else if c.is_alphabetic() || c == '_' {
            let (word, tail) = rest.split_at(word_len);
            let tok = if KEYWORDS.contains(&word) {
                Tok::Keyword
            } else if tail.starts_with('(') || tail.starts_with("!(") || tail.starts_with("![") {
                Tok::Func
            } else if c.is_uppercase() || PRIMITIVES.contains(&word) {
                Tok::Type
            } else {
                Tok::Ident
            };
            (word_len, tok)
        } else {
            (c.len_utf8(), Tok::Plain)
        };
        out.push((i..i + len, tok));
        i += len;
    }
    out
}

fn highlight(text: &str, name: &str, font: &FontId, t: &Theme) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = f32::INFINITY;
    for (range, tok) in tokenize(text, name) {
        job.append(&text[range], 0.0, TextFormat::simple(font.clone(), t.token(tok)));
    }
    if text.is_empty() {
        job.append("", 0.0, TextFormat::simple(font.clone(), t.fg));
    }
    job
}
#[cfg(test)]
mod tests {
    #[test]
    fn kaputte_korrektur_zuruecknehmen() {
        assert!(zuruecknehmen(0, 1, "neu", "neu"), "neuer Fehler: zurück");
        assert!(!zuruecknehmen(1, 1, "neu", "neu"), "gleich viele Fehler: bleibt");
        assert!(!zuruecknehmen(2, 0, "neu", "neu"), "weniger Fehler: bleibt");
        assert!(!zuruecknehmen(0, 1, "von Hand geändert", "neu"), "Nutzer hat weitergetippt: nichts überschreiben");
    }

    #[test]
    fn pfade_von_cargo_zum_geoeffneten_ordner() {
        let p = |dir: &str, root: &str, pfad: &str| relativ(Path::new(dir), Path::new(root), pfad);
        assert_eq!(p("C:/d/bot", "C:/d/bot", "src/main.rs"), "src/main.rs", "Projektordner offen");
        assert_eq!(p("C:/d/bot", "C:/d", "src/main.rs"), "bot/src/main.rs", "Desktop offen");
        assert_eq!(p("C:/d/bot", "C:/d/bot/src", "src/main.rs"), "main.rs", "nur src offen");
        assert_eq!(p("C:/d/bot", "C:/d/bot/src", "build.rs"), "build.rs", "außerhalb: unverändert");
    }

    use super::*;

    #[test]
    fn kuerzel_speichern_und_laden() {
        let keys = default_keys();
        let back = keys_from_json(&keys_to_json(&keys));
        assert_eq!(back.len(), keys.len());
        assert!(back.iter().zip(&keys).all(|(a, b)| a.0 == b.0 && a.1 == b.1));
        assert_eq!(key_text(&keys[0].1), "Strg+Umschalt+P");
    }

    /// Wartet, bis der Hintergrund den Ordner gelesen hat
    fn fertig_laden(app: &mut App, ctx: &egui::Context) {
        for _ in 0..1000 {
            app.poll(ctx);
            if !app.laedt {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("Ordner nicht geladen");
    }

    #[test]
    fn projekt_schliessen_und_wechseln() {
        let dir = std::env::temp_dir().join(format!("syntax-projekt-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok(); // Rest eines früheren Laufs mit derselben Prozessnummer
        for p in ["a", "b"] {
            backend::save(&dir, &format!("{p}/{p}.rs"), p, false).unwrap();
        }
        let ctx = egui::Context::default();
        let mut app = App::default();
        app.open_folder(&ctx, dir.join("a"));
        app.run_action(&ctx, Action::CloseFolder);
        std::thread::sleep(std::time::Duration::from_millis(100));
        app.poll(&ctx);
        assert!(app.files.is_empty(), "beim Laden geschlossen: es kommt nichts mehr nach");
        app.open_folder(&ctx, dir.join("a"));
        fertig_laden(&mut app, &ctx);
        app.open(0);
        let alt = app.tx.clone();
        app.run_action(&ctx, Action::CloseFolder);
        assert!(app.root.is_none() && app.files.is_empty() && app.tabs.is_empty() && app.active.is_none() && app.watch_alive.is_none());
        assert!(alt.send(Msg::Changed(Vec::new())).is_err(), "Nachrichten vom alten Projekt kommen nicht mehr an");

        app.open_folder(&ctx, dir.join("b"));
        fertig_laden(&mut app, &ctx);
        assert_eq!(app.files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["b.rs"]);
        // ungespeichert: erst fragen, nichts wegwerfen
        app.files[0].text = "neu".into();
        app.run_action(&ctx, Action::CloseFolder);
        assert!(app.quit_dialog == Some(Action::CloseFolder) && app.files[0].text == "neu");

        // im Speicher angelegt, auf der Platte gibt es den Namen schon: nicht überschreiben
        std::fs::write(dir.join("b/da.rs"), "wichtig").unwrap();
        app.files.push(File::new("da.rs", "leer"));
        assert!(!app.save_file(&ctx, 1));
        assert_eq!(std::fs::read_to_string(dir.join("b/da.rs")).unwrap(), "wichtig");
        app.close_folder(&ctx);
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Neuer deutscher Text ohne Übersetzung fällt hier auf, statt in der englischen Oberfläche
    #[test]
    fn oberflaeche_ganz_auf_englisch() {
        let en: HashMap<&str, &str> = EN.iter().copied().collect();
        assert_eq!(en.len(), EN.len(), "Text doppelt");
        for (name, _) in COMMANDS {
            assert!(en.contains_key(name), "{name}");
        }
        let literal = regex::Regex::new(r#""((?:[^"\\]|\\.)*)""#).unwrap();
        let deutsch = regex::Regex::new(r"[äöüÄÖÜß]|\b(Datei|Dateien|Zeile|Zeilen|Spalte|Ordner|Befehl|Suche|Suchen|Probleme|Ausgabe|Fertig|Abbrechen|Speichern|Kein|Keine|Noch|Erst|Neue|Nur|nicht|und|der|die|das|den|ein|einen|ist|mit|von|zum)\b").unwrap();
        let code = include_str!("main.rs").split("\nmod tests").next().unwrap();
        let offen: Vec<&str> = code
            .lines()
            .filter(|z| !z.trim_start().starts_with("//"))
            .flat_map(|z| literal.captures_iter(z).map(|c| c.get(1).unwrap().as_str()))
            // "Löschen fehlgeschlagen: {e}" übersetzt `uebersetzt`
            .filter(|t| deutsch.is_match(t) && !en.contains_key(t.split(": {").next().unwrap_or(t)))
            .collect();
        assert!(offen.is_empty(), "ohne Englisch: {offen:#?}");
    }

    /// Tippt in eine Python-Datei: Enter rückt ein, Tab nimmt den Vorschlag, sonst setzt er Leerzeichen
    #[cfg(neu)]
    #[test]
    fn python_tippen() {
        let ctx = egui::Context::default();
        let mut app = App::default();
        plugins::fuer_tests();
        app.files.push(File::new("a.py", "def f():"));
        app.active = Some(0);
        let bild = |app: &mut App, events: Vec<egui::Event>| {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900.0, 600.0))), events, focused: true, ..Default::default() };
            ctx.run_ui(raw, |ui| app.code(ui, 0)).textures_delta.clear();
        };
        let taste = |key| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE };
        let id = Id::unique(("code", "a.py"));
        bild(&mut app, vec![]);
        set_cursor(&ctx, id, 8);
        ctx.memory_mut(|m| m.request_focus(id));
        bild(&mut app, vec![]);
        bild(&mut app, vec![taste(Key::Enter)]);
        assert_eq!(app.files[0].text, "def f():\n    ");
        bild(&mut app, vec![egui::Event::Text("whi".into())]);
        bild(&mut app, vec![]);
        assert!(app.complete_open, "Vorschlag für while");
        bild(&mut app, vec![taste(Key::Tab)]);
        bild(&mut app, vec![]);
        assert_eq!(app.files[0].text, "def f():\n    while");
        assert!(!app.complete_open);
        bild(&mut app, vec![taste(Key::Tab)]);
        assert_eq!(app.files[0].text, "def f():\n    while   ");
    }

    /// Eine Frage ohne Zeilenende muss vor der Antwort da sein, sonst weiß keiner, was das Programm will
    #[test]
    fn terminal_fragt_und_bekommt_antwort() {
        let ctx = egui::Context::default();
        let mut app = App::default();
        app.run_terminal("set /p n=Name: & call echo Hallo %^n%");
        let warten = |app: &mut App, fertig: &dyn Fn(&App) -> bool| {
            for _ in 0..500 {
                app.poll(&ctx);
                if fertig(app) {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            panic!("kommt nicht: {:?} {:?}", app.term_lines, app.term_offen);
        };
        warten(&mut app, &|a| a.term_offen[0].contains("Name:"));
        app.term_eingabe("Jörg");
        warten(&mut app, &|a| a.term_pid.is_none());
        assert!(app.term_lines.iter().any(|z| z.starts_with("Name:") && z.ends_with("Jörg")), "{:?}", app.term_lines);
        assert!(app.term_lines.iter().any(|z| z.starts_with("Hallo J")), "{:?}", app.term_lines);
    }

    #[test]
    fn cursor_nach_dem_formatieren() {
        let (alt, neu) = ("fn  a( ){b();}", "fn a() {\n    b();\n}\n");
        assert_eq!(gleiche_stelle(alt, neu, alt.find('b').unwrap() + 1), neu.find('b').unwrap() + 1);
        assert_eq!(gleiche_stelle(alt, neu, 0), 0);
        assert_eq!(gleiche_stelle(alt, neu, 99), neu.trim_end().len());
    }

    /// Klick auf "Beheben" mit echtem cargo, bis nichts mehr nachkommt
    #[cfg(neu)]
    #[test]
    fn beheben_zieht_aufrufe_mit() {
        let dir = std::env::temp_dir().join("syntax_test_beheben");
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"x\"\nversion = \"0.1.0\"\nedition = \"2021\"\n[workspace]\n").unwrap();
        let ctx = egui::Context::default();
        let lauf = |code: &str, wahl: &dyn Fn(&Problem) -> bool| {
            std::fs::write(dir.join("src/main.rs"), code).unwrap();
            let mut app = App { root: Some(dir.clone()), clippy: false, ..App::default() };
            app.files = backend::load_folder(&dir).into_iter().map(|(path, text, crlf)| File { saved: text.clone(), path, text, crlf, on_disk: true }).collect();
            app.git_laeuft = true; // kein git im Test
            app.start_check();
            let mut geklickt = false;
            while app.checking || !geklickt {
                if let Ok(Msg::Check(p, _)) = app.rx.recv_timeout(std::time::Duration::from_secs(60)) {
                    app.problems = p;
                    app.checking = false;
                    app.geprueft = std::mem::take(&mut app.check_texte);
                    app.korrekturen_pruefen(&ctx);
                } else {
                    panic!("kein Ergebnis von cargo");
                }
                if !std::mem::replace(&mut geklickt, true) {
                    let i = app.problems.iter().position(wahl).expect("Fehler gefunden");
                    app.run_action(&ctx, Action::FixProblem(i));
                }
            }
            std::fs::read_to_string(dir.join("src/main.rs")).unwrap()
        };
        let code = "struct S {\n    n: u32,\n}\nfn mehr(s: &S) {\n    s.n += 1;\n}\nfn main() {\n    let s = S { n: 1 };\n    mehr(&s);\n    mehr(&s);\n    let z = 5;\n    z = 6;\n    println!(\"{} {z}\", s.n);\n}\n";
        let e = |c: &'static str| move |p: &Problem| p.code.as_deref() == Some(c);
        let neu = lauf(code, &e("E0594"));
        assert!(neu.contains("s: &mut S") && neu.matches("mehr(&mut s)").count() == 2 && neu.contains("let mut s ="), "{neu}");
        assert!(neu.contains("let z = 5"), "nur, was zum Klick gehört: {neu}");
        // die Zahl stimmt jetzt, erst dadurch sieht rustc die zwei anderen Fehler: der Fix bleibt trotzdem
        let neu = lauf("fn main() {\n    let a: i32 = \"5\";\n    let b = 1;\n    b = 2;\n    b = 3;\n    println!(\"{a}{b}\");\n}\n", &e("E0308"));
        assert!(neu.contains("let a: i32 = 5;") && neu.contains("let b = 1"), "{neu}");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(neu)]
    #[test]
    fn umbenennen_ganz_oder_gar_nicht() {
        let dir = std::env::temp_dir().join("syntax_test_umbenennen");
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"x\"\nversion = \"0.1.0\"\n").unwrap();
        let (haupt, modul) = ("mod a;\nfn main() {\n    a::laden();\n}\n", "pub fn laden() {}\n");
        std::fs::write(dir.join("src/main.rs"), haupt).unwrap();
        std::fs::write(dir.join("src/a.rs"), modul).unwrap();
        let ctx = egui::Context::default();
        let mut app = App { root: Some(dir.clone()), ..App::default() };
        app.files = backend::load_folder(&dir).into_iter().map(|(path, text, crlf)| File { saved: text.clone(), path, text, crlf, on_disk: true }).collect();
        app.checking = true; // kein echtes cargo im Test
        let lies = |p: &str| std::fs::read_to_string(dir.join(p)).unwrap();
        let u = |neu: &str| Umbenennen { datei: "src/a.rs".into(), byte: 7, alt: "laden".into(), neu: neu.into(), fehler: None, frisch: false };
        assert!(app.umbenennen_jetzt(&ctx, &u("main")).is_err() && lies("src/a.rs") == modul);
        app.umbenennen_jetzt(&ctx, &u("lesen")).unwrap();
        assert!(lies("src/main.rs").contains("a::lesen()") && lies("src/a.rs").contains("fn lesen()"));
        // der Check danach findet einen Fehler in einer der Dateien: beide kommen zurück
        app.geprueft = app.files.iter().map(|f| (f.path.clone(), f.saved.clone())).collect();
        app.problems = vec![Problem { path: "src/main.rs".into(), line: 0, end: 0, cols: 0..1, msg: String::new(), help: Vec::new(), is_error: true, fixes: Vec::new(), code: None }];
        app.korrekturen_pruefen(&ctx);
        assert_eq!((lies("src/main.rs"), lies("src/a.rs")), (haupt.to_owned(), modul.to_owned()));
        // mit offenen Fehlern lehnt Syntax ab, weil es nichts prüfen könnte
        assert!(app.umbenennen_jetzt(&ctx, &u("lesen")).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(not(neu))]
    #[test]
    fn umbenennen() {
        assert_eq!(rename_word("let Name = 5;\nprintln!(\"{}\", Name + Namen);", "Name", "name"), "let name = 5;\nprintln!(\"{}\", name + Namen);");
    }

    #[test]
    fn schemas() {
        assert!(THEMES.len() >= 20);
        let names: HashSet<_> = THEMES.iter().map(|t| t.0).collect();
        assert_eq!(names.len(), THEMES.len(), "Schema-Namen doppelt");
        assert_eq!(Theme::named("Nachtlila").map(|t| t.accent), Some(hex(0xa277ff)));
    }
}
