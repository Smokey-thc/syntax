#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui::{
    self, pos2, text::LayoutJob, vec2, Align, Align2, Color32, CornerRadius, FontId, Frame, Id,
    Key, KeyboardShortcut, Layout, Margin, Modifiers, Pos2, Rect, Response, RichText, ScrollArea,
    Sense, Shape, Stroke, TextEdit, TextFormat, Ui, UiBuilder, ViewportCommand,
};
use egui_phosphor::regular as ic;
use std::collections::{BTreeSet, HashSet};
use std::ops::Range;

const APP_NAME: &str = "Syntax";

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(APP_NAME)
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([720.0, 440.0])
            .with_decorations(false),
        ..Default::default()
    };
    eframe::run_native(
        APP_NAME,
        options,
        Box::new(|cc| {
            let mut fonts = egui::FontDefinitions::default();
            egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
            cc.egui_ctx.set_fonts(fonts);
            let app = App::default();
            app.theme.apply(&cc.egui_ctx);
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

impl Theme {
    const DARK: Theme = Theme {
        dark: true,
        chrome: hex(0x181818),
        editor: hex(0x1f1f1f),
        popup: hex(0x222222),
        border: hex(0x2b2b2b),
        input: hex(0x313131),
        hover: hex(0x2a2d2e),
        selected: hex(0x37373d),
        fg: hex(0xcccccc),
        strong: hex(0xffffff),
        dim: hex(0x8f8f8f),
        accent: hex(0x0078d4),
        selection: hex(0x264f78),
        line_hl: hex(0x282828),
        red: hex(0xf85149),
        yellow: hex(0xe2c08d),
        green: hex(0x73c991),
        syn_keyword: hex(0x569cd6),
        syn_type: hex(0x4ec9b0),
        syn_func: hex(0xdcdcaa),
        syn_string: hex(0xce9178),
        syn_number: hex(0xb5cea8),
        syn_comment: hex(0x6a9955),
        syn_ident: hex(0x9cdcfe),
    };
    const LIGHT: Theme = Theme {
        dark: false,
        chrome: hex(0xf8f8f8),
        editor: hex(0xffffff),
        popup: hex(0xffffff),
        border: hex(0xe0e0e0),
        input: hex(0xffffff),
        hover: hex(0xeeeeee),
        selected: hex(0xdfe6ee),
        fg: hex(0x3b3b3b),
        strong: hex(0x111111),
        dim: hex(0x6e6e6e),
        accent: hex(0x005fb8),
        selection: hex(0xadd6ff),
        line_hl: hex(0xf3f3f3),
        red: hex(0xc72e2e),
        yellow: hex(0x895503),
        green: hex(0x2e7d46),
        syn_keyword: hex(0x0000ff),
        syn_type: hex(0x267f99),
        syn_func: hex(0x795e26),
        syn_string: hex(0xa31515),
        syn_number: hex(0x098658),
        syn_comment: hex(0x008000),
        syn_ident: hex(0x001080),
    };

    fn apply(&self, ctx: &egui::Context) {
        ctx.set_theme(if self.dark { egui::Theme::Dark } else { egui::Theme::Light });
        ctx.all_styles_mut(|s| {
            let v = &mut s.visuals;
            v.panel_fill = self.chrome;
            v.window_fill = self.popup;
            v.window_stroke = Stroke::new(1.0_f32, self.border);
            v.window_corner_radius = CornerRadius::same(6);
            v.menu_corner_radius = CornerRadius::same(6);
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
                st.bg_stroke = Stroke::new(1.0_f32, self.border);
                st.fg_stroke = Stroke::new(1.0_f32, fg);
                st.corner_radius = CornerRadius::same(4);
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
    path: String,
    text: String,
    saved: String,
}

impl File {
    fn new(path: &str, text: &str) -> Self {
        Self { path: path.into(), text: text.into(), saved: text.into() }
    }
    fn name(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or(&self.path)
    }
    fn dirty(&self) -> bool {
        self.text != self.saved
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
struct Extension {
    name: String,
    desc: String,
    icon: &'static str,
    color: Color32,
    installed: bool,
}

#[allow(dead_code)]
struct Problem {
    path: String,
    line: usize, // ab 0 gezählt
    msg: String,
    is_error: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum View {
    Explorer,
    Search,
    Git,
    Debug,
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
    Save,
    CloseTab,
    Run,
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
    Quit,
}

const COMMANDS: &[(&str, &str, Action)] = &[
    ("Datei: Neue Datei", "Strg+N", Action::NewFile),
    ("Datei: Ordner öffnen …", "Strg+O", Action::OpenFolder),
    ("Datei: Speichern", "Strg+S", Action::Save),
    ("Datei: Editor schließen", "Strg+W", Action::CloseTab),
    ("Ausführen: Starten", "F5", Action::Run),
    ("Anzeigen: Explorer", "Strg+Umschalt+E", Action::ShowView(View::Explorer)),
    ("Anzeigen: Suche", "Strg+Umschalt+F", Action::ShowView(View::Search)),
    ("Anzeigen: Quellcodeverwaltung", "Strg+Umschalt+G", Action::ShowView(View::Git)),
    ("Anzeigen: Erweiterungen", "Strg+Umschalt+X", Action::ShowView(View::Extensions)),
    ("Anzeigen: Terminal", "", Action::ShowTerminal),
    ("Anzeigen: Seitenleiste umschalten", "Strg+B", Action::ToggleSidebar),
    ("Anzeigen: Panel umschalten", "Strg+J", Action::TogglePanel),
    ("Anzeigen: Minimap umschalten", "", Action::ToggleMinimap),
    ("Einstellungen: Farbschema wechseln", "", Action::ToggleTheme),
    ("Editor: Schrift vergrößern", "", Action::FontBigger),
    ("Editor: Schrift verkleinern", "", Action::FontSmaller),
    ("Anwendung: Beenden", "", Action::Quit),
];

struct App {
    theme: Theme,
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
    extensions: Vec<Extension>,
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
}

impl Default for App {
    fn default() -> Self {
        Self {
            theme: Theme::DARK,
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
            extensions: Vec::new(),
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
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, root: &mut Ui, _: &mut eframe::Frame) {
        let ctx = &root.ctx().clone();
        window_resize_edges(ctx);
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
        if let Some(a) = act {
            self.run_action(ctx, a);
            ctx.request_repaint();
        }
        self.delete_dialog(ctx);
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
            Action::OpenFolder => self.notify(ctx, "Ordner öffnen ist noch nicht eingebaut"),
            Action::Save => {
                // TODO: self.files[i].text mit std::fs::write speichern und danach
                // self.files[i].saved = self.files[i].text.clone(); setzen
                if self.active.is_some() {
                    self.notify(ctx, "Speichern ist noch nicht eingebaut");
                }
            }
            Action::CloseTab => {
                if let Some(i) = self.active {
                    self.close(i);
                }
            }
            Action::Run => {
                self.panel = true;
                self.panel_tab = PanelTab::Terminal;
                self.run_terminal("cargo run");
            }
            Action::ToggleSidebar => self.sidebar ^= true,
            Action::TogglePanel => self.panel ^= true,
            Action::ToggleMinimap => self.minimap ^= true,
            Action::ToggleTheme => {
                self.theme = if self.theme.dark { Theme::LIGHT } else { Theme::DARK };
                self.theme.apply(ctx);
            }
            Action::ShowView(v) => {
                self.view = v;
                self.sidebar = true;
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
                self.open(i);
                self.jump_to = line;
            }
            Action::Find if self.active.is_some() => {
                self.find.get_or_insert_with(String::new);
                self.find_focus = true;
            }
            Action::Find => {} // ohne offene Datei gibt's nichts zu suchen
            Action::Quit => ctx.send_viewport_cmd(ViewportCommand::Close),
        }
    }

    /// Terminal-Eingabe. Führt nichts aus, gibt nur Text aus.
    fn run_terminal(&mut self, cmd: &str) {
        if cmd.trim() == "clear" {
            self.term_lines.clear();
            return;
        }
        self.term_lines.push(format!("$ {cmd}"));
        if !cmd.trim().is_empty() {
            self.term_lines.push("Noch keine Shell angebunden".into());
        }
    }

    /// Neue Datei in einem Ordner, z. B. "src/" ("" = ganz oben). Danach direkt umbenennen.
    fn new_file_in(&mut self, folder: &str) {
        let path = self.free_path(&format!("{folder}neu.txt"));
        self.files.push(File::new(&path, ""));
        let i = self.files.len() - 1;
        self.open(i);
        self.start_rename(i);
    }

    /// Hängt eine Zahl an, falls es den Pfad schon gibt: neu.txt -> neu-2.txt
    fn free_path(&self, path: &str) -> String {
        let name_start = path.rfind('/').map_or(0, |k| k + 1);
        let dot = path[name_start..].rfind('.').filter(|k| *k > 0).map_or(path.len(), |k| name_start + k);
        let (stem, ending) = path.split_at(dot);
        let mut result = path.to_owned();
        let mut n = 2;
        while self.files.iter().any(|f| f.path == result) {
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
            // TODO: hier mit std::fs::rename wirklich umbenennen
            self.changes.retain(|c| c.path != old);
            self.files[i].path = new;
        }
    }

    fn delete_file(&mut self, i: usize) {
        // TODO: hier wirklich von der Platte löschen
        self.close(i);
        let file = self.files.remove(i);
        self.changes.retain(|c| c.path != file.path);
        self.rename = None;
        // Alle Dateien dahinter sind eine Nummer nach vorne gerutscht
        for k in self.tabs.iter_mut().chain(self.active.iter_mut()) {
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
            ui.label(RichText::new(format!("{} löschen?", self.files[i].name())).size(17.0).color(t.strong));
            ui.add_space(4.0);
            ui.label("Das kannst du nicht rückgängig machen.");
            ui.add_space(12.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let red = egui::Button::new(RichText::new("Löschen").color(Color32::WHITE)).fill(hex(0xc42b1c));
                if ui.add(red).clicked() {
                    self.delete_file(i);
                    self.confirm_delete = None;
                }
                if ui.button("Abbrechen").clicked() {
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
        self.toast = Some((msg.into(), ctx.input(|i| i.time) + 3.5));
    }

    fn shortcuts(&mut self, ctx: &egui::Context) -> Option<Action> {
        const C: Modifiers = Modifiers::COMMAND;
        const CS: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);
        // Kombis mit Umschalt zuerst, sonst schnappt sich Strg+P auch Strg+Umschalt+P.
        let map = [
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
            (Modifiers::NONE, Key::F5, Action::Run),
        ];
        ctx.input_mut(|i| {
            // Strg+Umschalt+X kommt bei egui als "Ausschneiden" an, also hier abfangen
            if i.modifiers.command && i.modifiers.shift && i.events.contains(&egui::Event::Cut) {
                i.events.retain(|e| *e != egui::Event::Cut);
                return Some(Action::ShowView(View::Extensions));
            }
            map.iter()
                .find(|(m, k, _)| i.consume_shortcut(&KeyboardShortcut::new(*m, *k)))
                .map(|(_, _, a)| *a)
        })
    }
}

//  Titel, Aktivitätsleiste, Status 

type MenuItems = &'static [(&'static str, &'static str, Action)];

const MENUS: &[(&str, MenuItems)] = &[
    ("Datei", &[
        ("Neue Datei", "Strg+N", Action::NewFile),
        ("Ordner öffnen …", "Strg+O", Action::OpenFolder),
        ("Speichern", "Strg+S", Action::Save),
        ("Editor schließen", "Strg+W", Action::CloseTab),
        ("Beenden", "", Action::Quit),
    ]),
    ("Ansicht", &[
        ("Befehlspalette …", "Strg+Umschalt+P", Action::Commands),
        ("Seitenleiste", "Strg+B", Action::ToggleSidebar),
        ("Panel", "Strg+J", Action::TogglePanel),
        ("Minimap", "", Action::ToggleMinimap),
        ("Farbschema wechseln", "", Action::ToggleTheme),
        ("Schrift vergrößern", "", Action::FontBigger),
        ("Schrift verkleinern", "", Action::FontSmaller),
    ]),
    ("Gehe zu", &[("Datei …", "Strg+P", Action::QuickOpen)]),
    ("Ausführen", &[("Starten", "F5", Action::Run)]),
    ("Terminal", &[("Terminal anzeigen", "", Action::ShowTerminal)]),
];

impl App {
    fn title_bar(&mut self, root: &mut Ui, ctx: &egui::Context, act: &mut Option<Action>) {
        let t = self.theme;
        egui::Panel::top("title").exact_size(36.0).frame(Frame::new().fill(t.chrome)).show(root, |ui| {
            let full = ui.max_rect();
            let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
            let drag = ui.interact(full, Id::unique("title_drag"), Sense::click_and_drag());
            if drag.double_clicked() {
                ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
            } else if drag.drag_started_by(egui::PointerButton::Primary) {
                ctx.send_viewport_cmd(ViewportCommand::StartDrag);
            }

            // Logo, Name und Menüs links
            let mut left =
                ui.new_child(UiBuilder::new().max_rect(full).layout(Layout::left_to_right(Align::Center)));
            left.add_space(12.0);
            left.label(RichText::new(ic::CODE).size(18.0).color(t.accent));
            left.label(RichText::new(APP_NAME).size(13.5).color(t.strong));
            left.add_space(6.0);
            let mut menu_end = 0.0;
            egui::MenuBar::new().ui(&mut left, |ui| {
                for (name, items) in MENUS {
                    let menu = ui.menu_button(*name, |ui| {
                        ui.set_min_width(240.0);
                        for (label, key, a) in *items {
                            if ui.add(egui::Button::new(*label).shortcut_text(*key)).clicked() {
                                *act = Some(*a);
                                ui.close();
                            }
                        }
                    });
                    menu_end = menu.response.rect.right();
                }
            });

            // Fensterknöpfe rechts
            let mut right =
                ui.new_child(UiBuilder::new().max_rect(full).layout(Layout::right_to_left(Align::Center)));
            right.spacing_mut().item_spacing.x = 0.0;
            let wb = vec2(44.0, 36.0);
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
            let w = (hi - lo).min(420.0);
            if w > 110.0 {
                let cx = full.center().x.clamp(lo + w / 2.0, hi - w / 2.0);
                let r = Rect::from_center_size(pos2(cx, full.center().y), vec2(w, 24.0));
                let resp = ui
                    .interact(r, Id::unique("command_center"), Sense::click())
                    .on_hover_text("Strg+P");
                let bg = if resp.hovered() { t.selected } else { t.hover };
                ui.painter().rect(r, 5.0, bg, Stroke::new(1.0_f32, t.border), egui::StrokeKind::Inside);
                let label = format!("{}  Datei suchen", ic::MAGNIFYING_GLASS);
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
        let panel = egui::Panel::left("activity").exact_size(48.0).resizable(false);
        panel.frame(Frame::new().fill(t.chrome)).show(root, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for (view, icon, tip) in [
                (View::Explorer, ic::FILES, "Explorer"),
                (View::Search, ic::MAGNIFYING_GLASS, "Suche"),
                (View::Git, ic::GIT_BRANCH, "Quellcodeverwaltung"),
                (View::Debug, ic::BUG, "Ausführen und Debuggen"),
                (View::Extensions, ic::SQUARES_FOUR, "Erweiterungen"),
            ] {
                let (r, resp) = ui.allocate_exact_size(vec2(48.0, 48.0), Sense::click());
                let on = self.sidebar && self.view == view;
                let col = if on || resp.hovered() { t.strong } else { t.dim };
                ui.painter().text(r.center(), Align2::CENTER_CENTER, icon, FontId::proportional(24.0), col);
                if on {
                    ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(2.0, r.height())), 0.0, t.accent);
                }
                if view == View::Git && badge > 0 {
                    let c = r.center() + vec2(10.0, 9.0);
                    ui.painter().circle_filled(c, 8.0, t.accent);
                    ui.painter().text(c, Align2::CENTER_CENTER, badge, FontId::proportional(10.0), Color32::WHITE);
                }
                if resp.on_hover_text(tip).clicked() {
                    *act = Some(if on { Action::ToggleSidebar } else { Action::ShowView(view) });
                }
            }
            ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
                ui.add_space(6.0);
                ui.visuals_mut().button_frame = false;
                ui.menu_button(RichText::new(ic::GEAR).size(24.0), |ui| {
                    ui.set_min_width(200.0);
                    for (label, a) in [
                        ("Befehlspalette …", Action::Commands),
                        ("Farbschema wechseln", Action::ToggleTheme),
                        ("Minimap umschalten", Action::ToggleMinimap),
                    ] {
                        if ui.button(label).clicked() {
                            *act = Some(a);
                            ui.close();
                        }
                    }
                });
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
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_space(6.0);
                    if item(ui, if t.dark { ic::SUN } else { ic::MOON }.into()) {
                        *act = Some(Action::ToggleTheme);
                    }
                    if let Some(i) = self.active {
                        let (l, c) = self.cursor;
                        for s in [
                            language(self.files[i].name()).to_owned(),
                            "UTF-8".to_owned(),
                            format!("Zeile {l}, Spalte {c}"),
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
                View::Explorer => "EXPLORER",
                View::Search => "SUCHE",
                View::Git => "QUELLCODEVERWALTUNG",
                View::Debug => "AUSFÜHREN UND DEBUGGEN",
                View::Extensions => "ERWEITERUNGEN",
            };
            ui.horizontal(|ui| {
                ui.set_height(35.0);
                ui.add_space(16.0);
                ui.label(RichText::new(title).size(11.0).color(t.dim));
                if self.view == View::Explorer {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_space(8.0);
                        let s = vec2(24.0, 24.0);
                        if icon_button(ui, ic::ARROWS_IN_LINE_VERTICAL, 16.0, s, "Ordner einklappen", &t, None).clicked() {
                            self.open_dirs.clear();
                        }
                        if icon_button(ui, ic::FILE_PLUS, 16.0, s, "Neue Datei", &t, None).clicked() {
                            *act = Some(Action::NewFile);
                        }
                    });
                }
            });
            ScrollArea::vertical().id_salt(title).auto_shrink([false, false]).show(ui, |ui| match self.view {
                View::Explorer => {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    if self.files.is_empty() {
                        padded(ui, |ui| {
                            ui.label(RichText::new("Noch keine Dateien").color(t.dim));
                            ui.add_space(8.0);
                            if primary_button(ui, &format!("{}  Neue Datei", ic::FILE_PLUS), true, &t).clicked() {
                                *act = Some(Action::NewFile);
                            }
                        });
                    }
                    self.tree(ui, "", 0, act);
                    // Rechtsklick auf die leere Fläche unter den Dateien
                    let rest = ui.allocate_response(ui.available_size(), Sense::click());
                    rest.context_menu(|ui| {
                        ui.set_min_width(180.0);
                        if ui.button(format!("{}  Neue Datei", ic::FILE_PLUS)).clicked() {
                            *act = Some(Action::NewFile);
                            ui.close();
                        }
                    });
                }
                View::Search => padded(ui, |ui| self.search_view(ui, act)),
                View::Git => padded(ui, |ui| self.git_view(ui, act)),
                View::Debug => padded(ui, |ui| {
                    ui.add(egui::Label::new("Startet dein Programm im Terminal.").wrap());
                    ui.add_space(6.0);
                    if primary_button(ui, &format!("{}  Starten", ic::PLAY), true, &t).clicked() {
                        *act = Some(Action::Run);
                    }
                }),
                View::Extensions => padded(ui, |ui| self.extensions_view(ui)),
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
                if ui.button(format!("{}  Neue Datei", ic::FILE_PLUS)).clicked() {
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
            let (icon, col) = file_icon(&name, &t);
            row_text(ui, r, indent + 16.0, icon, 16.0, col);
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
            let change = self.changes.iter().find(|c| c.path == self.files[i].path);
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
                if ui.button(format!("{}  Neue Datei", ic::FILE_PLUS)).clicked() {
                    self.new_file_in(prefix);
                    ui.close();
                }
                for (icon, label, a) in [
                    (ic::PENCIL_SIMPLE, "Umbenennen", Action::StartRename(i)),
                    (ic::COPY, "Duplizieren", Action::Duplicate(i)),
                ] {
                    if ui.button(format!("{icon}  {label}")).clicked() {
                        *act = Some(a);
                        ui.close();
                    }
                }
                if ui.button(format!("{}  Pfad kopieren", ic::LINK)).clicked() {
                    ui.ctx().copy_text(format!("{prefix}{name}"));
                    ui.close();
                }
                ui.separator();
                if ui.button(RichText::new(format!("{}  Löschen", ic::TRASH)).color(t.red)).clicked() {
                    *act = Some(Action::AskDelete(i));
                    ui.close();
                }
            });
        }
    }

    fn search_view(&mut self, ui: &mut Ui, act: &mut Option<Action>) {
        let t = self.theme;
        input(ui, &mut self.search, "Suchen");
        ui.checkbox(&mut self.match_case, "Groß-/Kleinschreibung");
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
            0 => "Keine Ergebnisse".to_owned(),
            1 => "1 Zeile gefunden".to_owned(),
            n => format!("{n} Zeilen gefunden"),
        };
        ui.label(RichText::new(msg).color(t.dim));
    }

    fn git_view(&mut self, ui: &mut Ui, act: &mut Option<Action>) {
        let t = self.theme;
        input(ui, &mut self.commit_msg, "Commit-Nachricht");
        let ready = !self.commit_msg.trim().is_empty() && self.changes.iter().any(|c| c.staged);
        if primary_button(ui, &format!("{}  Commit", ic::CHECK), ready, &t)
            .on_disabled_hover_text("Erst Nachricht schreiben und was bereitstellen")
            .clicked()
        {
            // TODO: echtes git commit
            self.notify(ui.ctx(), "Commit ist noch nicht eingebaut");
        }
        for (staged, title) in [(true, "Bereitgestellt"), (false, "Änderungen")] {
            if !self.changes.iter().any(|c| c.staged == staged) {
                continue;
            }
            ui.add_space(8.0);
            ui.label(RichText::new(title).size(12.0).color(t.dim));
            for c in self.changes.iter_mut().filter(|c| c.staged == staged) {
                let (r, resp) = list_row(ui, 24.0, false, &t);
                let name = c.path.rsplit('/').next().unwrap_or(&c.path);
                let (icon, col) = file_icon(name, &t);
                row_text(ui, r, 6.0, icon, 15.0, col);
                row_text(ui, r.with_max_x(r.right() - 48.0), 28.0, name, 13.5, t.fg);
                let kp = r.right_center() - vec2(10.0, 0.0);
                let kc = change_color(c.kind, &t);
                ui.painter().text(kp, Align2::CENTER_CENTER, c.kind, FontId::proportional(12.0), kc);
                let br = Rect::from_center_size(r.right_center() - vec2(34.0, 0.0), vec2(22.0, 22.0));
                let mut child = ui.new_child(UiBuilder::new().max_rect(br).id_salt((&c.path, "stage")));
                let (icon, tip) = if staged { (ic::MINUS, "Zurücknehmen") } else { (ic::PLUS, "Bereitstellen") };
                if icon_button(&mut child, icon, 14.0, br.size(), tip, &t, None).clicked() {
                    c.staged = !c.staged;
                } else if resp.clicked() {
                    *act = self.files.iter().position(|f| f.path == c.path).map(|i| Action::OpenFile(i, None));
                }
            }
        }
        if self.changes.is_empty() {
            ui.add_space(8.0);
            ui.label(RichText::new("Keine Änderungen").color(t.dim));
        }
    }

    fn extensions_view(&mut self, ui: &mut Ui) {
        let t = self.theme;
        input(ui, &mut self.ext_filter, "Erweiterungen suchen");
        ui.add_space(4.0);
        if self.extensions.is_empty() {
            ui.label(RichText::new("Noch keine Erweiterungen").color(t.dim));
        }
        let needle = self.ext_filter.to_lowercase();
        for e in self.extensions.iter_mut().filter(|e| e.name.to_lowercase().contains(&needle)) {
            let (r, _) = list_row(ui, 72.0, false, &t);
            let logo = Rect::from_min_size(r.min + vec2(4.0, 8.0), vec2(40.0, 40.0));
            ui.painter().rect_filled(logo, 6.0, e.color);
            ui.painter().text(logo.center(), Align2::CENTER_CENTER, e.icon, FontId::proportional(22.0), Color32::WHITE);
            let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
            let x = logo.right() + 10.0;
            p.text(pos2(x, r.top() + 7.0), Align2::LEFT_TOP, &e.name, FontId::proportional(13.5), t.strong);
            p.text(pos2(x, r.top() + 25.0), Align2::LEFT_TOP, &e.desc, FontId::proportional(12.0), t.fg);
            let label = if e.installed { "Entfernen" } else { "Installieren" };
            let br = Rect::from_min_size(pos2(x, r.bottom() - 27.0), vec2(82.0, 21.0));
            let (fill, fg) = if e.installed { (t.input, t.fg) } else { (t.accent, Color32::WHITE) };
            if ui.put(br, egui::Button::new(RichText::new(label).size(11.0).color(fg)).fill(fill)).clicked() {
                e.installed = !e.installed;
            }
            // `put` verschiebt den Cursor nicht zuverlässig, also Zeile sauber abschließen
            ui.advance_cursor_after_rect(r);
        }
    }
}

//  Unteres Panel 

impl App {
    fn bottom_panel(&mut self, root: &mut Ui, ctx: &egui::Context, act: &mut Option<Action>) {
        let t = self.theme;
        let problems_label = match self.problems.len() {
            0 => "PROBLEME".to_owned(),
            n => format!("PROBLEME  {n}"),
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
                    (PanelTab::Output, "AUSGABE"),
                    (PanelTab::Terminal, "TERMINAL"),
                ] {
                    let on = self.panel_tab == tab;
                    let text = RichText::new(label).size(11.5).color(if on { t.strong } else { t.dim });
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
                                ui.label(RichText::new("Noch keine Ausgabe").color(t.dim));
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
            ui.label(RichText::new("Keine Probleme gefunden").color(t.dim));
        }
        for p in &self.problems {
            // Datei gelöscht oder umbenannt? Dann Problem überspringen
            let Some(file) = self.files.iter().position(|f| f.path == p.path) else { continue };
            let (icon, col) = if p.is_error { (ic::X_CIRCLE, t.red) } else { (ic::WARNING, t.yellow) };
            let (r, resp) = list_row(ui, 24.0, false, &t);
            row_text(ui, r, 4.0, icon, 15.0, col);
            let m = row_text(ui, r, 26.0, &p.msg, 13.0, t.fg);
            let place = format!("{}  Zeile {}", p.path, p.line + 1);
            row_text(ui, r, m.right() - r.left() + 12.0, &place, 12.0, t.dim);
            if resp.clicked() {
                *act = Some(Action::OpenFile(file, Some(p.line)));
            }
        }
    }

    fn terminal(&mut self, ui: &mut Ui) {
        let t = self.theme;
        ui.spacing_mut().item_spacing.y = 2.0;
        for l in &self.term_lines {
            let col = if l.starts_with('$') { t.strong } else { t.fg };
            ui.add(egui::Label::new(RichText::new(l).monospace().color(col)).wrap().selectable(true));
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new("$").monospace().color(t.green));
            let edit = TextEdit::singleline(&mut self.term_input).font(egui::TextStyle::Monospace);
            let resp = ui.add(edit.frame(Frame::NONE).margin(Margin::ZERO).desired_width(f32::INFINITY));
            if std::mem::take(&mut self.term_focus) {
                resp.request_focus();
            }
            if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                let cmd = std::mem::take(&mut self.term_input);
                self.run_terminal(&cmd);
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
            self.find_bar(ui, editor);
        });
    }

    /// Suchleiste oben rechts im Editor (Strg+F). Nur Oberfläche – Treffer liefert später das Backend.
    fn find_bar(&mut self, ui: &mut Ui, editor: Rect) {
        if self.find.is_some() && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.find = None;
        }
        let Some(query) = &mut self.find else { return };
        let t = self.theme;
        let mut close = false;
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
                        .hint_text("Suchen (⇅ für Verlauf)")
                        .frame(Frame::NONE)
                        .margin(Margin::ZERO);
                    let resp = ui.put(text_r, edit);
                    if std::mem::take(&mut self.find_focus) {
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
                        let resp = ui.interact(r, Id::unique(("find_opt", k)), Sense::click()).on_hover_text(tip);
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
                    ui.add_sized(vec2(96.0, 24.0), egui::Label::new(RichText::new("Keine Ergebnisse").size(12.5).color(t.fg)));
                    // Ausgegraut, solange es keine Treffer gibt
                    ui.add_enabled_ui(false, |ui| {
                        icon_button(ui, ic::ARROW_UP, 16.0, s, "Vorheriger Treffer (Umschalt+Enter)", &t, None);
                        icon_button(ui, ic::ARROW_DOWN, 16.0, s, "Nächster Treffer (Enter)", &t, None);
                    });
                    icon_button(ui, ic::TEXT_ALIGN_JUSTIFY, 16.0, s, "In Auswahl suchen (Alt+L)", &t, None);
                    close = icon_button(ui, ic::X, 16.0, s, "Schließen (Esc)", &t, None).clicked();
                });
            });
        });
        if close {
            self.find = None;
        }
    }

    fn welcome(&self, ui: &mut Ui, act: &mut Option<Action>) {
        let t = self.theme;
        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() / 2.0 - 140.0).max(10.0));
            ui.label(RichText::new(ic::CODE).size(80.0).color(t.accent));
            ui.label(RichText::new(APP_NAME).size(30.0).color(t.strong));
            ui.add_space(18.0);
            for (label, key, a) in [
                ("Alle Befehle anzeigen", "Strg+Umschalt+P", Action::Commands),
                ("Zu Datei wechseln", "Strg+P", Action::QuickOpen),
                ("Neue Datei", "Strg+N", Action::NewFile),
            ] {
                let (r, resp) = ui.allocate_exact_size(vec2(330.0, 28.0), Sense::click());
                if resp.hovered() {
                    ui.painter().rect_filled(r, 4.0, t.hover);
                }
                row_text(ui, r, 10.0, label, 13.5, t.fg);
                let kp = r.right_center() - vec2(10.0, 0.0);
                ui.painter().text(kp, Align2::RIGHT_CENTER, key, FontId::proportional(12.5), t.dim);
                if resp.clicked() {
                    *act = Some(a);
                }
            }
        });
    }

    fn tab_bar(&mut self, ui: &mut Ui, act: &mut Option<Action>) {
        let t = self.theme;
        let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::hover());
        ui.painter().rect_filled(bar, 0.0, t.chrome);
        ui.painter().hline(bar.x_range(), bar.bottom() - 0.5, Stroke::new(1.0_f32, t.border));
        let run = bar.with_min_x(bar.right() - 40.0);
        let mut run_ui = ui.new_child(UiBuilder::new().max_rect(run).layout(Layout::left_to_right(Align::Center)));
        if icon_button(&mut run_ui, ic::PLAY, 16.0, vec2(30.0, 26.0), "Starten (F5)", &t, None).clicked() {
            *act = Some(Action::Run);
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
                        p.rect_filled(r, 0.0, t.editor);
                        p.hline(r.x_range(), r.top() + 1.0, Stroke::new(2.0_f32, t.accent));
                    }
                    p.vline(r.right() - 0.5, r.y_range(), Stroke::new(1.0_f32, t.border));
                    let (icon, icol) = file_icon(f.name(), &t);
                    row_text(ui, r, 12.0, icon, 16.0, icol);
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
        let (row_h, char_w) = ui.fonts_mut(|f| (f.row_height(&font), f.glyph_width(&font, '0')));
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

        let name = self.files[active].name().to_owned();
        let mut child = ui.new_child(UiBuilder::new().max_rect(code));
        child.set_clip_rect(code.intersect(ui.clip_rect()));
        let mut scroll = ScrollArea::both().id_salt(("scroll", id)).auto_shrink([false, false]);
        if let Some(y) = self.scroll_to.take() {
            scroll = scroll.vertical_scroll_offset(y);
        }
        let text = &mut self.files[active].text;
        let cursor = &mut self.cursor;
        let out = scroll.show(&mut child, |ui| {
            let line_bg = ui.painter().add(Shape::Noop);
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
            if let Some(range) = o.cursor_range {
                let lc = o.galley.layout_from_cursor(range.primary);
                *cursor = (lc.row + 1, lc.column.0 + 1);
                if o.response.has_focus() && range.is_empty() {
                    let y = o.galley_pos.y + o.galley.pos_from_cursor(range.primary).top();
                    let r = Rect::from_min_size(pos2(code.left(), y), vec2(code.width(), row_h));
                    ui.painter().set(line_bg, Shape::rect_filled(r, 0.0, t.line_hl));
                }
            }
            (o.galley_pos.y, o.galley.rect.height() / o.galley.rows.len() as f32)
        });
        let (text_top, row_h) = out.inner;

        // Zeilennummern: nur die sichtbaren zeichnen
        let p = ui.painter().with_clip_rect(gutter);
        let first = (out.state.clamped_offset().y / row_h).floor().max(0.0) as usize;
        let count = (gutter.height() / row_h) as usize + 2;
        for n in first..(first + count).min(lines) {
            let col = if n + 1 == self.cursor.0 { t.fg } else { t.dim.gamma_multiply(0.8) };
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
                    let hits = COMMANDS.iter().filter(|c| c.0.to_lowercase().contains(&q));
                    hits.map(|c| (c.0.into(), c.1.into(), c.2)).collect()
                } else {
                    let q = query.trim().to_lowercase();
                    let hits = self.files.iter().enumerate().filter(|(_, f)| f.path.to_lowercase().contains(&q));
                    hits.map(|(i, f)| (f.name().into(), f.path.clone(), Action::OpenFile(i, None))).collect()
                };
                if items.is_empty() {
                    ui.label(RichText::new("Keine Treffer").color(t.dim));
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
    ui.add(TextEdit::singleline(text).hint_text(hint).desired_width(f32::INFINITY).margin(Margin::symmetric(8, 5)))
}

fn set_cursor(ctx: &egui::Context, id: Id, char_index: usize) {
    let mut st = egui::text_edit::TextEditState::load(ctx, id).unwrap_or_default();
    let c = egui::text::CCursor::new(char_index);
    st.cursor.set_char_range(Some(egui::text::CCursorRange::one(c)));
    st.store(ctx, id);
}

fn primary_button(ui: &mut Ui, label: &str, enabled: bool, t: &Theme) -> Response {
    let b = egui::Button::new(RichText::new(label).color(Color32::WHITE))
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
    resp.on_hover_text(tip)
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
    if kind == 'U' { t.green } else { t.yellow }
}

fn file_icon(name: &str, t: &Theme) -> (&'static str, Color32) {
    match name.rsplit('.').next().unwrap_or("") {
        "rs" => (ic::FILE_RS, hex(0xd9774a)),
        "json" => (ic::BRACKETS_CURLY, t.yellow),
        "toml" => (ic::GEAR_SIX, t.dim),
        "md" => (ic::MARKDOWN_LOGO, hex(0x4a9fd9)),
        "gitignore" => (ic::GIT_DIFF, hex(0xd9774a)),
        _ => (ic::FILE_TEXT, t.dim),
    }
}

fn language(name: &str) -> &'static str {
    match name.rsplit('.').next().unwrap_or("") {
        "rs" => "Rust",
        "json" => "JSON",
        "toml" => "TOML",
        "md" => "Markdown",
        _ => "Nur Text",
    }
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

#[derive(Clone, Copy, PartialEq)]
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