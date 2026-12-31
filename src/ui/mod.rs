//! The window: navigation on the left, the current view in the middle.
//!
//! The place to work is the workspace (`workspace`): the family tree around one person with
//! the fields of the selected person next to it. Everything else is lists, charts and reports.
//!
//! Views never change data themselves. They push an `Action`; all actions are carried out
//! at the end of the frame, so nothing is borrowed while the tree changes.

mod charts;
mod connect;
mod editor;
mod geomap;
mod lebenswelt;
mod lists;
mod map;
mod places;
mod prints;
use crate::i18n::{Lang, tn, t, tf};
pub use prints::{PrintKind, paper_size};
mod record;
mod reports;
pub mod script;
pub use charts::Format as ChartFormat;
pub mod style;
mod trees;
mod updates;
mod widgets;
mod workspace;

use std::collections::HashMap;
use std::path::PathBuf;

use egui::{Align, Layout, RichText};

use crate::edit::{self, NewPerson, Relation, Who};
use crate::model::{RecordType, Sex, Tree, TreeInfo};
use crate::store::Store;

/// How often the window looks whether another program changed the tree.
const SYNC_SECONDS: f64 = 1.0;

pub const DEMO_GEDCOM: &[u8] = include_bytes!("../../assets/beispiel.ged");
pub const DEMO_PLACES: &str = include_str!("../../assets/beispiel-orte.csv");

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum ChartKind {
    Ancestors,
    /// Five generations of ancestors folded onto one sheet.
    Compact,
    Descendants,
    /// The fan of the ancestors, by generation or with time as the radius.
    Fan,
    /// Where the family lived, played back on the map.
    GeoMap,
    /// The family as one person knew it at one point of their life.
    Lebenswelt,
}

impl ChartKind {
    pub const ALL: [ChartKind; 6] = [ChartKind::Ancestors, ChartKind::Compact, ChartKind::Descendants, ChartKind::Fan, ChartKind::GeoMap, ChartKind::Lebenswelt];

    pub fn label(self) -> &'static str {
        match self {
            ChartKind::Ancestors => t!("Ahnentafel"),
            ChartKind::Compact => t!("Kompakte Ahnentafel"),
            ChartKind::Descendants => t!("Nachkommen"),
            ChartKind::Fan => t!("Fächer"),
            ChartKind::GeoMap => t!("GeoMap"),
            ChartKind::Lebenswelt => t!("Lebenswelt"),
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum View {
    /// The tree around this person with the entry form ("" in a tree without persons).
    Workspace(String),
    Home,
    Trees,
    List(RecordType),
    Record(String),
    Chart(ChartKind, String),
    /// A decorated report for a sheet of paper, starting from this person.
    Print(PrintKind, String),
    Relation,
    Places,
    Map,
    Stats,
    Calendar,
    Checks,
    Duplicates,
    Changes,
    Search,
}

/// What a new or chosen person is added as.
#[derive(Clone, Debug, PartialEq)]
pub enum PersonTarget {
    Standalone,
    Relative { anchor: String, relation: Relation, family: Option<String> },
    Family { fam: String, as_child: bool },
}

/// Where the record chosen in the picker goes.
#[derive(Clone, Debug, PartialEq)]
pub enum PickTarget {
    /// The value of the line at this path of the record being edited.
    Editor(Vec<usize>),
    RelationA,
    RelationB,
    ChartRoot,
    Person(PersonTarget),
    /// The source of the person being entered.
    Draft,
    /// A source for the `nth` line with this tag of a record (empty tag: the record itself).
    Cite { record: String, tag: String, nth: usize },
}

pub enum Action {
    /// Show a view. A person's record opens in the workspace; `Page` shows the record itself.
    Go(View),
    Page(String),
    /// Select a person in the workspace.
    Select(String),
    /// Save what was typed into the entry form (done before every action anyway).
    Flush,
    SetSticky(Option<String>),
    Cite { record: String, tag: String, nth: usize, source: String },
    Uncite { record: String, tag: String, nth: usize, citation: usize },
    /// The source of the person being entered.
    DraftSource(String),
    /// Notes that a person is dead without a date.
    MarkDead(String),
    /// Closes the form of a new person (asks if something was typed).
    LeaveEntry,
    DropEntry,
    /// Shows or folds away the column with the fields of a person.
    FoldDetails(bool),
    /// Opens the page of a record with its GEDCOM text for editing.
    EditRaw(String),
    RemoveFact { record: String, tag: String, nth: usize },
    AddChild { anchor: String, family: Option<String> },
    Back,
    Forward,
    OpenTree(i64),
    ImportDialog,
    Import(PathBuf),
    /// The same file once more: a second tree.
    ImportAgain(PathBuf),
    LoadDemo,
    NewTree,
    ExportDialog { tree: i64, utf8: bool },
    Export { tree: i64, utf8: bool, path: PathBuf },
    RenameTree { id: i64, name: String, title: String },
    MediaDirDialog(i64),
    DeleteTree(i64),
    Edit(String),
    SaveEdit,
    CancelEdit,
    SaveRaw,
    /// Save what is open although the record was changed by another program.
    SaveOver,
    /// Save the record being edited and go on, unless it could not be saved.
    SaveAnd(Option<Box<Action>>),
    NewRecord(RecordType),
    Delete(String),
    PersonDialog(PersonTarget),
    AddPerson { target: PersonTarget, new: Option<NewPerson>, existing: Option<String> },
    Unlink { fam: String, person: String },
    SortChildren(String),
    Merge { keep: String, drop: String },
    Undo,
    Redo,
    Pick { rtype: RecordType, target: PickTarget },
    Picked { target: PickTarget, xref: String },
    SetLocation { path: Vec<String>, coords: Option<(f64, f64)> },
    /// Coordinates for several places, each from the largest part down.
    SetLocations(Vec<(Vec<String>, (f64, f64))>),
    /// Search the coordinates of these places (as written in the tree) on the internet.
    Geocode(Vec<String>),
    ShowOnMap { lon: f64, lat: f64 },
    ImportPlacesDialog,
    ExportPlacesDialog,
    ExportChart(charts::Format),
    ExportPrint(PrintKind, charts::Format),
    /// Opens the print dialog for the chart or report that is shown.
    PrintSheet,
    /// Shows what is new in the version that was found.
    ShowUpdate,
    InstallUpdate,
    /// Shows how an AI program is connected.
    ShowConnect,
    Confirm { title: String, text: String, button: String, then: Box<Action> },
    Info(String),
    Error(String),
    Quit,
}

pub enum Dialog {
    Confirm { title: String, text: String, button: String, then: Option<Box<Action>> },
    /// The record being edited has changes; `then` is what the user wanted to do.
    Unsaved { then: Option<Box<Action>> },
    /// Somebody was typed but not created; `create` does that, `then` is what the user wanted.
    HalfEntered { name: String, create: Option<Box<Action>>, then: Option<Box<Action>> },
    Person { target: PersonTarget, new: NewPerson },
    Pick { rtype: RecordType, target: PickTarget, filter: String },
    Rename { id: i64, name: String, title: String },
    /// A new version of the program.
    Update(crate::update::Release),
    /// What to paste into an AI program.
    Connect(connect::Connect),
}

pub struct Status {
    pub text: String,
    pub error: bool,
    pub until: f64,
}

#[derive(Default)]
pub struct ListState {
    pub filter: String,
    pub sort: usize,
    pub descending: bool,
}

/// Everything computed from the tree, thrown away when the tree changes.
#[derive(Default)]
pub struct Cache {
    key: (u64, u64),
    pub lists: HashMap<RecordType, Vec<lists::Row>>,
    pub order: HashMap<RecordType, (String, usize, bool, Vec<usize>)>,
    pub places: Option<Vec<crate::places::Place>>,
    pub place_names: Option<Vec<String>>,
    /// Places with the most used first (suggestions while typing).
    pub place_ranked: Option<Vec<String>>,
    pub locations: Option<crate::places::Locations>,
    pub stats: Option<crate::stats::Stats>,
    pub findings: Option<Vec<crate::checks::Finding>>,
    /// The folded text of each finding the filter looks in.
    pub findings_hay: Option<Vec<String>>,
    /// The anniversaries of (year, month, day or whole month).
    pub anniversaries: HashMap<(i32, u32, Option<u32>), Vec<crate::stats::Anniversary>>,
    pub duplicates: Option<Vec<crate::checks::Duplicate>>,
    pub search: Option<(String, Vec<(RecordType, Vec<String>)>)>,
    pub scene: Option<(String, crate::chart::Scene)>,
    /// What the GeoMap plays back, with the settings it was made for.
    pub journey: Option<(String, crate::geomap::Journey)>,
    /// The Lebenswelt with the settings it was made for.
    pub lebenswelt: Option<(String, Result<crate::lebenswelt::View, String>)>,
    pub log: Option<Vec<crate::store::LogEntry>>,
    pub undo: Option<(Option<String>, Option<String>)>,
}

pub struct App {
    pub store: Store,
    pub trees: Vec<TreeInfo>,
    pub tree: Option<Tree>,
    epoch: u64,
    pub view: View,
    back: Vec<View>,
    forward: Vec<View>,
    pub actions: Vec<Action>,
    status: Option<Status>,
    dialog: Option<Dialog>,
    cache: Cache,
    /// The person charts start from when none is given.
    focus: Option<String>,
    search: String,
    focus_search: bool,
    lists: HashMap<RecordType, ListState>,
    editor: Option<editor::Editor>,
    raw: Option<editor::RawEdit>,
    show_raw: bool,
    chart: charts::ChartState,
    geomap: geomap::GeoMapState,
    lebenswelt: lebenswelt::LebensweltState,
    print: prints::PrintState,
    ws: workspace::Workspace,
    relation: (Option<String>, Option<String>),
    places: places::PlacesState,
    map: map::MapState,
    calendar: reports::CalendarState,
    checks: reports::ChecksState,
    changes_selected: Option<i64>,
    /// A record that was just created and the revision of the tree then: given up without
    /// an entry, it is taken away again.
    fresh: Option<(String, i64)>,
    /// When a click led to another view.
    view_since: f64,
    /// The window may close: nothing is open any more, or the user said so.
    closing: bool,
    update: updates::UpdateState,
    /// What was typed into the dialog for a new person before the picker was opened from it.
    typed_person: Option<(PersonTarget, NewPerson)>,
    /// When the database was last asked whether another program changed the tree.
    synced: f64,
    now: f64,
    script: Option<script::Script>,
    script_requests: Vec<script::Request>,
}

impl App {
    pub fn new(ctx: &egui::Context, store: Store) -> App {
        style::install_fonts(ctx);
        style::apply(ctx);
        egui_extras::install_image_loaders(ctx);
        let mut store = store;
        store.update_chan = store.setting("update_chan").as_deref() != Some("0");
        let (year, (_, month, _)) = { let t = crate::date::today(); (t.1.0, t.1) };
        let mut app = App {
            trees: Vec::new(),
            tree: None,
            epoch: 1,
            view: View::Home,
            back: Vec::new(),
            forward: Vec::new(),
            actions: Vec::new(),
            status: None,
            dialog: None,
            cache: Cache::default(),
            focus: None,
            search: String::new(),
            focus_search: false,
            lists: HashMap::new(),
            editor: None,
            raw: None,
            show_raw: false,
            chart: charts::ChartState::default(),
            geomap: geomap::GeoMapState::default(),
            lebenswelt: lebenswelt::LebensweltState::default(),
            print: prints::PrintState::default(),
            ws: workspace::Workspace::default(),
            relation: (None, None),
            places: places::PlacesState::default(),
            map: map::MapState::new(store.setting("online_map").as_deref() == Some("1")),
            calendar: reports::CalendarState { year, month, living_only: false },
            checks: reports::ChecksState::default(),
            changes_selected: None,
            fresh: None,
            view_since: f64::MIN,
            closing: false,
            update: updates::UpdateState::default(),
            typed_person: None,
            synced: 0.0,
            now: 0.0,
            script: script::Script::from_env(),
            script_requests: Vec::new(),
            store,
        };
        app.trees = app.store.trees().unwrap_or_default();
        let last = app.store.setting("last_tree").and_then(|v| v.parse::<i64>().ok());
        let open = last.filter(|id| app.trees.iter().any(|t| t.id == *id)).or_else(|| app.trees.first().map(|t| t.id));
        if let Some(id) = open {
            app.open_tree(id);
            // Straight to where one works: the tree around the person looked at last.
            if let Some(person) = app.focus_person() {
                app.view = View::Workspace(person.clone());
                app.ws.selected = Some(person);
            }
        }
        app
    }

    // ----- state -----

    fn open_tree(&mut self, id: i64) {
        match self.store.load(id) {
            Ok(tree) => {
                self.focus = self.store.setting(&format!("focus_{id}")).filter(|x| tree.person(x).is_some());
                self.ws = workspace::Workspace::default();
                self.ws.folded = self.store.setting("details_folded").as_deref() == Some("1");
                self.ws.sticky = self.store.setting(&format!("sticky_{id}")).filter(|x| tree.get(x).is_some());
                self.tree = Some(tree);
                let _ = self.store.set_setting("last_tree", &id.to_string());
            }
            Err(e) => {
                self.tree = None;
                self.error(e.to_string());
            }
        }
        self.epoch += 1;
        self.editor = None;
        self.raw = None;
        self.back.clear();
        self.forward.clear();
        self.relation = (None, None);
        self.changes_selected = None;
        self.fresh = None;
        // A filter or a title typed for one tree would only puzzle in another.
        self.lists.clear();
        self.checks = reports::ChecksState::default();
        self.print.forget_tree();
        self.map.forget_tree();
        self.geomap.forget_tree();
        self.places.stop();
        self.places = places::PlacesState::default();
        self.trees = self.store.trees().unwrap_or_default();
    }

    /// Reads the tree again after undo or redo changed the database.
    fn reload(&mut self) {
        if let Some(id) = self.tree.as_ref().map(|t| t.info.id) {
            match self.store.load(id) {
                Ok(tree) => self.tree = Some(tree),
                Err(e) => self.error(e.to_string()),
            }
            self.epoch += 1;
        }
    }

    /// Another program (the MCP server, a second window) may have changed the tree: reads it
    /// again. What is being typed stays, unless the same thing was changed there.
    fn sync(&mut self) {
        let Some(tree) = self.tree.as_ref().filter(|t| self.store.is_stale(t)) else { return };
        let id = tree.info.id;
        self.store.refresh_settings();
        self.trees = self.store.trees().unwrap_or_default();
        if !self.trees.iter().any(|t| t.id == id) {
            self.tree = None;
            self.epoch += 1;
            self.editor = None;
            self.raw = None;
            self.ws.reset();
            self.back.clear();
            self.forward.clear();
            self.view = View::Trees;
            self.error(t!("Dieser Stammbaum wurde inzwischen von einem anderen Programm gelöscht."));
            return;
        }
        self.reload();
        self.leave_missing();
        let lost = self.rebase_form();
        if !lost.is_empty() {
            self.error(tf!("Ein anderes Programm hat inzwischen dasselbe geändert. Deine Eingabe wurde nicht übernommen: {}", lost.join(", ")));
        } else if !self.status.as_ref().is_some_and(|s| s.error) {
            if let Ok(Some((_, label))) = self.store.next_step(id, true) {
                self.info(tf!("Von einem anderen Programm geändert – {label}"));
            }
        }
    }

    /// Leaves the page of a record that does not exist any more.
    fn leave_missing(&mut self) {
        let gone = |x: &str| self.tree.as_ref().is_some_and(|t| t.get(x).is_none());
        if self.has_unsaved() && self.editor.as_ref().map(|e| &e.xref).or(self.raw.as_ref().map(|r| &r.xref)).is_some_and(|x| gone(x)) {
            self.editor = None;
            self.raw = None;
            self.error(t!("Der Datensatz wurde inzwischen gelöscht. Deine Eingabe wurde nicht übernommen."));
        }
        if let Some(tree) = &self.tree {
            self.ws.selected = self.ws.selected.take().filter(|x| tree.get(x).is_some());
        }
        if let (Some(tree), View::Record(x) | View::Chart(_, x) | View::Print(_, x) | View::Workspace(x)) = (&self.tree, &self.view) {
            if !x.is_empty() && tree.get(x).is_none() {
                self.view = if matches!(self.view, View::Workspace(_)) { View::Workspace(self.focus_person().unwrap_or_default()) } else { View::Home };
            }
        }
    }

    /// The language of the program, as chosen by the user ("": that of the computer).
    fn choose_language(&mut self, code: &str) {
        if let Err(e) = self.store.set_setting(crate::i18n::SETTING, code) {
            self.error(e.to_string());
        }
        crate::i18n::set_lang(crate::i18n::chosen(Some(code)));
        // Lists, drawings and findings contain texts.
        self.epoch += 1;
        self.status = None;
    }

    /// The box to choose the language in; every language is written in itself.
    pub(super) fn language_box(&mut self, ui: &mut egui::Ui) {
        let saved = self.store.setting(crate::i18n::SETTING).unwrap_or_default();
        let mut code = saved.clone();
        let system = tf!("Wie der Computer ({})", Lang::of_system().name());
        let shown = Lang::from_code(&code).map_or(system.clone(), |l| l.name().to_string());
        let combo = egui::ComboBox::from_id_salt("language").selected_text(shown).width(200.0).height(420.0).show_ui(ui, |ui| {
            ui.selectable_value(&mut code, String::new(), system);
            for lang in Lang::ALL {
                ui.selectable_value(&mut code, lang.code().to_string(), lang.name());
            }
        });
        combo.response.on_hover_text(t!("Sprache des Programms, der Diagramme und der Drucke. Deine Daten bleiben, wie sie sind.")).widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, t!("Sprache")));
        if code != saved {
            self.choose_language(&code);
        }
    }

    fn refresh_cache(&mut self) {
        let key = (self.epoch, self.tree.as_ref().map(|t| t.generation).unwrap_or(0));
        if self.cache.key != key {
            self.cache = Cache { key, ..Cache::default() };
        }
    }

    pub fn info(&mut self, text: impl Into<String>) {
        let text = text.into();
        // Long messages stay longer.
        let seconds = (4.0 + text.chars().count() as f64 * 0.07).clamp(6.0, 20.0);
        self.status = Some(Status { text, error: false, until: self.now + seconds });
    }

    pub fn error(&mut self, text: impl Into<String>) {
        self.status = Some(Status { text: text.into(), error: true, until: f64::MAX });
    }

    /// The person charts and "new relative" start from: the one looked at last, else the
    /// first person of the tree.
    pub fn focus_person(&self) -> Option<String> {
        let tree = self.tree.as_ref()?;
        self.focus.clone().filter(|x| tree.person(x).is_some()).or_else(|| tree.of_type(RecordType::Individual).next().map(|r| r.xref().to_string()))
    }

    fn has_unsaved(&self) -> bool {
        self.editor.as_ref().is_some_and(|e| e.dirty()) || self.raw.as_ref().is_some_and(|r| r.dirty())
    }

    fn set_view(&mut self, view: View) {
        if view == self.view {
            return;
        }
        let old = std::mem::replace(&mut self.view, view);
        self.back.push(old);
        if self.back.len() > 200 {
            self.back.remove(0);
        }
        self.forward.clear();
        self.entered_view();
    }

    /// Takes away a record that was just created and never filled in.
    fn drop_fresh(&mut self) -> bool {
        let Some((xref, revision)) = self.fresh.take() else { return false };
        let Some(tree) = self.tree.as_mut().filter(|t| t.revision == revision && t.get(&xref).is_some()) else { return false };
        // Refused if another program was quicker: then its step would be taken back.
        if !matches!(self.store.undo_tree(tree), Ok(Some(_))) {
            return false;
        }
        let gone = |v: &View| matches!(v, View::Record(x) if *x == xref);
        self.back.retain(|v| !gone(v));
        self.forward.retain(|v| !gone(v));
        true
    }

    fn entered_view(&mut self) {
        self.drop_fresh();
        self.editor = None;
        self.raw = None;
        self.show_raw = false;
        self.ws.reset();
        if let View::Workspace(xref) = &self.view {
            self.ws.selected = Some(xref.clone());
        }
        if let View::Record(xref) | View::Chart(_, xref) | View::Print(_, xref) | View::Workspace(xref) = self.view.clone() {
            self.remember_person(&xref);
        }
    }

    /// The person looked at last: charts and the workspace start from it.
    fn remember_person(&mut self, xref: &str) {
        if let Some(tree) = &self.tree {
            if tree.person(xref).is_some() {
                self.focus = Some(xref.to_string());
                let _ = self.store.set_setting(&format!("focus_{}", tree.info.id), xref);
            }
        }
    }

    /// The message in the status bar, if one is showing.
    pub fn status_text(&self) -> Option<&str> {
        self.status.as_ref().map(|s| s.text.as_str())
    }

    pub fn title(&self) -> String {
        let tree = self.tree.as_ref();
        match &self.view {
            View::Workspace(_) => t!("Stammbaum").into(),
            View::Home => t!("Übersicht").into(),
            View::Trees => t!("Stammbäume").into(),
            View::List(t) => t.plural().to_string(),
            View::Record(x) => tree.map(|t| t.title(x)).unwrap_or_default(),
            View::Chart(k, x) => format!("{} – {}", k.label(), tree.map(|t| t.person_name(x)).unwrap_or_default()),
            View::Print(k, x) => format!("{} – {}", k.label(), tree.map(|t| t.person_name(x)).unwrap_or_default()),
            View::Relation => t!("Verwandtschaft").into(),
            View::Places => t!("Orte").into(),
            View::Map => t!("Karte").into(),
            View::Stats => t!("Statistik").into(),
            View::Calendar => t!("Jahrestage").into(),
            View::Checks => t!("Prüfung").into(),
            View::Duplicates => t!("Dubletten").into(),
            View::Changes => t!("Änderungen").into(),
            View::Search => t!("Suche").into(),
        }
    }

    // ----- frame -----

    /// One frame of the whole window.
    pub fn frame(&mut self, ui: &mut egui::Ui) {
        self.now = ui.input(|i| i.time);
        self.flush_when_window_is_left(ui.ctx());
        // Closing the window asks like every other way out if something is not saved.
        if ui.input(|i| i.viewport().close_requested()) && !self.closing && (self.has_unsaved() || self.half_entered().is_some()) {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.actions.push(Action::Quit);
        }
        if self.now - self.synced >= SYNC_SECONDS || self.now < self.synced {
            self.synced = self.now;
            self.sync();
        }
        ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(SYNC_SECONDS));
        self.refresh_cache();
        self.poll_update();
        self.shortcuts(ui.ctx());
        egui::Panel::left("nav").exact_size(196.0).resizable(false).show(ui, |ui| self.sidebar(ui));
        egui::Panel::top("top").show(ui, |ui| self.topbar(ui));
        if self.status.as_ref().is_some_and(|s| s.until < self.now) {
            self.status = None;
        }
        // Always there: a bar that comes and goes would renumber every widget after it, and
        // the field being typed in would lose the keyboard.
        egui::Panel::bottom("status").show(ui, |ui| self.status_bar(ui));
        egui::CentralPanel::default_margins().show(ui, |ui| {
            self.content(ui);
            // The second click of a double click belongs to the view that is gone; it must
            // not hit what has appeared under the mouse.
            if self.now - self.view_since < SECOND_CLICK_SECONDS {
                ui.interact(ui.ctx().content_rect(), egui::Id::unique("second-click"), egui::Sense::CLICK | egui::Sense::DRAG);
            }
        });
        self.dialogs(ui.ctx());
        let before = self.view.clone();
        self.run_actions(ui.ctx());
        if self.view != before && ui.input(|i| i.pointer.any_released()) {
            self.view_since = self.now;
        }
        let requests = std::mem::take(&mut self.script_requests);
        for request in requests {
            self.script_request(ui.ctx(), request);
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        use egui::{Key, KeyboardShortcut, Modifiers};
        if self.dialog.is_some() {
            return;
        }
        let typing = ctx.egui_wants_keyboard_input();
        let hit = |ctx: &egui::Context, m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(m, k)));
        if hit(ctx, Modifiers::COMMAND, Key::F) {
            self.focus_search = true;
        }
        if hit(ctx, Modifiers::COMMAND, Key::S) {
            if self.show_raw && self.raw.is_some() {
                self.actions.push(Action::SaveRaw);
            } else if self.editor.is_some() {
                self.actions.push(Action::SaveEdit);
            } else {
                self.actions.push(Action::Flush);
            }
        }
        // ⌘[ and ⌘] cannot be typed on a German keyboard: there it is ⌘Ö and ⌘Ä, as in the Finder.
        if hit(ctx, Modifiers::COMMAND, Key::OpenBracket) || hit(ctx, Modifiers::COMMAND, Key::Semicolon) {
            self.actions.push(Action::Back);
        }
        if hit(ctx, Modifiers::COMMAND, Key::CloseBracket) || hit(ctx, Modifiers::COMMAND, Key::Quote) {
            self.actions.push(Action::Forward);
        }
        if !typing {
            // These are on every keyboard.
            if hit(ctx, Modifiers::ALT, Key::ArrowLeft) {
                self.actions.push(Action::Back);
            }
            if hit(ctx, Modifiers::ALT, Key::ArrowRight) {
                self.actions.push(Action::Forward);
            }
        }
        if !typing || self.entry_is_saved(ctx) {
            if hit(ctx, Modifiers::COMMAND | Modifiers::SHIFT, Key::Z) {
                self.actions.push(Action::Redo);
            } else if hit(ctx, Modifiers::COMMAND, Key::Z) {
                self.actions.push(Action::Undo);
            }
        }
    }

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.0);
        ui.label(RichText::new("TreeCraft").font(style::bold(18.0)));
        ui.add_space(4.0);
        self.update_notice(ui);
        let current = self.tree.as_ref().map(|t| t.info.id);
        let name = self.tree.as_ref().map(|t| t.info.title.clone()).unwrap_or_else(|| t!("Kein Stammbaum").into());
        egui::ComboBox::from_id_salt("tree").width(ui.available_width() - 8.0).selected_text(name).show_ui(ui, |ui| {
            for info in &self.trees {
                if ui.selectable_label(current == Some(info.id), &info.title).clicked() && current != Some(info.id) {
                    self.actions.push(Action::OpenTree(info.id));
                }
            }
            ui.separator();
            if ui.selectable_label(false, t!("Stammbäume verwalten …")).clicked() {
                self.actions.push(Action::Go(View::Trees));
            }
        }).response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, t!("Stammbaum wählen")));
        ui.add_space(6.0);
        let has_tree = self.tree.is_some();
        let focus = self.focus_person();
        let counts: HashMap<RecordType, usize> = match &self.tree {
            Some(tree) => RecordType::MAIN.iter().map(|t| (*t, tree.count(*t))).collect(),
            None => HashMap::new(),
        };
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.with_layout(Layout::top_down_justified(Align::LEFT), |ui| {
                let item = |ui: &mut egui::Ui, this: &mut App, label: &str, count: Option<usize>, view: View, on: bool| {
                    let text = match count {
                        Some(n) => format!("{label}  ·  {n}"),
                        None => label.to_string(),
                    };
                    if ui.add_enabled(has_tree || view == View::Trees || view == View::Home, egui::Button::selectable(on, text)).on_hover_text(view_help(&view)).on_disabled_hover_text(t!("Dafür muss ein Stammbaum geöffnet sein.")).clicked() {
                        this.actions.push(Action::Go(view));
                    }
                };
                let group = |ui: &mut egui::Ui, text: &str| {
                    ui.add_space(8.0);
                    ui.label(RichText::new(text).small().weak());
                };
                let v = self.view.clone();
                item(ui, self, t!("Stammbaum"), None, View::Workspace(focus.clone().unwrap_or_default()), matches!(v, View::Workspace(_)));
                item(ui, self, t!("Übersicht"), None, View::Home, v == View::Home);
                group(ui, t!("DATEN"));
                for t in [RecordType::Individual, RecordType::Family, RecordType::Source, RecordType::Repository, RecordType::Note, RecordType::Media] {
                    let on = v == View::List(t) || matches!((&v, &self.tree), (View::Record(x), Some(tree)) if tree.get(x).is_some_and(|r| r.rtype == t));
                    item(ui, self, t.plural(), counts.get(&t).copied(), View::List(t), on);
                }
                group(ui, t!("DIAGRAMME"));
                for kind in ChartKind::ALL {
                    let on = matches!(&v, View::Chart(k, _) if *k == kind);
                    item(ui, self, kind.label(), None, View::Chart(kind, focus.clone().unwrap_or_default()), on);
                }
                item(ui, self, t!("Verwandtschaft"), None, View::Relation, v == View::Relation);
                group(ui, t!("BERICHTE"));
                for kind in PrintKind::ALL {
                    let on = matches!(&v, View::Print(k, _) if *k == kind);
                    item(ui, self, kind.label(), None, View::Print(kind, focus.clone().unwrap_or_default()), on);
                }
                group(ui, t!("ORTE"));
                item(ui, self, t!("Orte"), None, View::Places, v == View::Places);
                item(ui, self, t!("Karte"), None, View::Map, v == View::Map);
                group(ui, t!("AUSWERTUNG"));
                item(ui, self, t!("Statistik"), None, View::Stats, v == View::Stats);
                item(ui, self, t!("Jahrestage"), None, View::Calendar, v == View::Calendar);
                item(ui, self, t!("Prüfung"), None, View::Checks, v == View::Checks);
                item(ui, self, t!("Dubletten"), None, View::Duplicates, v == View::Duplicates);
                item(ui, self, t!("Änderungen"), None, View::Changes, v == View::Changes);
                group(ui, t!("VERWALTUNG"));
                item(ui, self, t!("Stammbäume"), None, View::Trees, v == View::Trees);
                if ui.add(egui::Button::selectable(false, t!("Mit KI verbinden …"))).on_hover_text(t!("Claude, ChatGPT oder eine andere KI mit deinen Stammbäumen arbeiten lassen")).clicked() {
                    self.actions.push(Action::ShowConnect);
                }
                ui.add_space(12.0);
                ui.label(RichText::new(tf!("Version {}", env!("CARGO_PKG_VERSION"))).small().weak());
                ui.add_space(6.0);
            });
        });
    }

    fn topbar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui.add_enabled(!self.back.is_empty(), egui::Button::new("◀")).on_hover_text(format!("{} ({})", t!("Zur vorigen Ansicht"), crate::i18n::shortcut(if crate::i18n::lang() == Lang::De { "⌘Ö" } else { "⌥←" }))).on_disabled_hover_text(t!("Es gibt keine vorige Ansicht.")).clicked() {
                self.actions.push(Action::Back);
            }
            if ui.add_enabled(!self.forward.is_empty(), egui::Button::new("▶")).on_hover_text(format!("{} ({})", t!("Wieder vorwärts"), crate::i18n::shortcut(if crate::i18n::lang() == Lang::De { "⌘Ä" } else { "⌥→" }))).on_disabled_hover_text(t!("Vorwärts geht es erst, nachdem du zurückgegangen bist.")).clicked() {
                self.actions.push(Action::Forward);
            }
            ui.add_space(4.0);
            // What the buttons on the right need stays free, however long the name is.
            let room = (ui.available_width() - 300.0).max(160.0);
            let search_width = (room * 0.45).clamp(90.0, 220.0);
            ui.scope(|ui| {
                ui.set_max_width(room - search_width);
                ui.add(egui::Label::new(RichText::new(self.title()).font(style::semibold(15.0))).truncate());
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.tree.is_some() {
                    if self.cache.undo.is_none() {
                        self.cache.undo = self.tree.as_ref().map(|t| self.store.undo_state(t.info.id));
                    }
                    let (undo, redo) = self.cache.undo.clone().unwrap_or((None, None));
                    if ui.add_enabled(redo.is_some(), egui::Button::new(t!("Wiederholen"))).on_hover_text(tf!("Stellt wieder her: {} (⇧⌘Z)", redo.unwrap_or_default())).on_disabled_hover_text(t!("Es gibt nichts zu wiederholen.")).clicked() {
                        self.actions.push(Action::Redo);
                    }
                    if ui.add_enabled(undo.is_some(), egui::Button::new(t!("Rückgängig"))).on_hover_text(tf!("Nimmt zurück: {} (⌘Z)", undo.unwrap_or_default())).on_disabled_hover_text(t!("Es gibt nichts zurückzunehmen.")).clicked() {
                        self.actions.push(Action::Undo);
                    }
                    ui.add_space(4.0);
                    if ui.button(t!("+ Person")).on_hover_text(t!("Legt eine Person ohne Verbindung zu anderen an. Verwandte lassen sich im Stammbaum an den leeren Kästchen anlegen.")).clicked() {
                        self.actions.push(Action::PersonDialog(PersonTarget::Standalone));
                    }
                    ui.add_space(4.0);
                    let field = ui.add(egui::TextEdit::singleline(&mut self.search).hint_text(t!("Suchen (⌘F)")).desired_width(search_width)).on_hover_text(t!("Sucht im ganzen Stammbaum: Namen, Orte, Quellen, Notizen und Kennungen wie I12"));
                    if std::mem::take(&mut self.focus_search) {
                        field.request_focus();
                    }
                    if field.changed() || (field.gained_focus() && !self.search.is_empty()) {
                        if self.view != View::Search && !self.search.trim().is_empty() {
                            self.actions.push(Action::Go(View::Search));
                        }
                    }
                }
            });
        });
        ui.add_space(2.0);
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        let mut close = false;
        ui.horizontal(|ui| {
            ui.set_min_height(22.0);
            match &self.status {
                Some(status) => {
                    let color = if status.error { style::ERROR } else { ui.visuals().text_color() };
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        close = ui.small_button("×").on_hover_text(t!("Meldung schließen")).clicked();
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            ui.add(egui::Label::new(RichText::new(&status.text).color(color)).truncate());
                        });
                    });
                }
                None => {
                    let text = match &self.tree {
                        Some(tree) => {
                            let n = tree.records.iter().filter(|r| !r.node.xref.is_empty()).count();
                            format!("{}  ·  {}", tree.info.title, tn!(n, "1 Datensatz", "{n} Datensätze"))
                        },
                        None => t!("Kein Stammbaum geöffnet").to_string(),
                    };
                    ui.label(RichText::new(text).small().weak());
                }
            }
        });
        if close {
            self.status = None;
        }
    }

    fn content(&mut self, ui: &mut egui::Ui) {
        if self.tree.is_none() && !matches!(self.view, View::Trees) {
            self.welcome(ui);
            return;
        }
        match self.view.clone() {
            View::Workspace(x) => self.workspace_view(ui, &x),
            View::Home => self.home(ui),
            View::Trees => self.trees_view(ui),
            View::List(t) => self.list_view(ui, t),
            View::Record(x) => self.record_view(ui, &x),
            View::Chart(kind, x) => self.chart_view(ui, kind, &x),
            View::Print(kind, x) => self.print_view(ui, kind, &x),
            View::Relation => self.relation_view(ui),
            View::Places => self.places_view(ui),
            View::Map => self.map_view(ui),
            View::Stats => self.stats_view(ui),
            View::Calendar => self.calendar_view(ui),
            View::Checks => self.checks_view(ui),
            View::Duplicates => self.duplicates_view(ui),
            View::Changes => self.changes_view(ui),
            View::Search => self.search_view(ui),
        }
    }

    // ----- dialogs -----

    fn dialogs(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.dialog.take() else { return };
        let mut keep = true;
        let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        egui::Modal::new(egui::Id::unique("dialog")).show(ctx, |ui| match &mut dialog {
            Dialog::Confirm { title, text, button, then } => {
                ui.set_width(420.0);
                ui.label(RichText::new(title.as_str()).font(style::semibold(16.0)));
                ui.add_space(6.0);
                ui.label(text.as_str());
                ui.add_space(10.0);
                let for_good = matches!(then.as_deref(), Some(Action::DeleteTree(_) | Action::CancelEdit | Action::SaveOver | Action::SetLocation { coords: None, .. }));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let yes = ui.button(button.as_str());
                    if yes.clicked() {
                        self.actions.extend(then.take().map(|a| *a));
                        keep = false;
                    }
                    let no = ui.button(t!("Abbrechen"));
                    if no.clicked() {
                        keep = false;
                    }
                    // Enter says yes, but not to what cannot be undone.
                    first_focus(ui, if for_good { &no } else { &yes });
                });
            }
            Dialog::Unsaved { then } => {
                ui.set_width(420.0);
                ui.label(RichText::new(t!("Änderungen sichern?")).font(style::semibold(16.0)));
                ui.add_space(6.0);
                ui.label(t!("Der Datensatz wurde geändert, aber noch nicht gesichert."));
                ui.add_space(10.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let save = ui.button(t!("Sichern"));
                    first_focus(ui, &save);
                    if save.clicked() {
                        self.actions.push(Action::SaveAnd(then.take()));
                        keep = false;
                    }
                    if ui.button(t!("Verwerfen")).clicked() {
                        self.actions.push(Action::CancelEdit);
                        self.actions.extend(then.take().map(|a| *a));
                        keep = false;
                    }
                    if ui.button(t!("Abbrechen")).clicked() {
                        keep = false;
                    }
                });
            }
            Dialog::HalfEntered { name, create, then } => {
                ui.set_width(420.0);
                ui.label(RichText::new(t!("Person anlegen?")).font(style::semibold(16.0)));
                ui.add_space(6.0);
                ui.label(tf!("{name} ist noch nicht angelegt."));
                ui.add_space(10.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let yes = ui.button(t!("Anlegen"));
                    first_focus(ui, &yes);
                    if yes.clicked() {
                        self.actions.extend(create.take().map(|a| *a));
                        self.actions.extend(then.take().map(|a| *a));
                        keep = false;
                    }
                    if ui.button(t!("Verwerfen")).clicked() {
                        self.actions.push(Action::DropEntry);
                        self.actions.extend(then.take().map(|a| *a));
                        keep = false;
                    }
                    if ui.button(t!("Weiter eingeben")).clicked() {
                        keep = false;
                    }
                });
            }
            Dialog::Person { target, new } => keep = self.person_dialog(ui, target, new),
            Dialog::Pick { rtype, target, filter } => keep = self.pick_dialog(ui, *rtype, target, filter),
            Dialog::Connect(state) => {
                let program = std::env::current_exe().unwrap_or_else(|_| "TreeCraft".into());
                let tree = self.tree.as_ref().map(|t| (t.info.name.as_str(), t.info.title.as_str()));
                // Only a folder of one's own has to be named.
                let data = std::env::var_os("TREECRAFT_DATA").and_then(|_| self.store.path.parent());
                // Another `claude` than the one that is found (tests).
                let claude = self.store.setting("claude_program").map(Into::into);
                keep = connect::dialog(ui, state, program, claude, tree, data);
            }
            Dialog::Update(release) => keep = updates::dialog(ui, release, &mut self.actions),
            Dialog::Rename { id, name, title } => {
                ui.set_width(420.0);
                ui.label(RichText::new(t!("Stammbaum umbenennen")).font(style::semibold(16.0)));
                ui.add_space(6.0);
                egui::Grid::new("rename").num_columns(2).show(ui, |ui| {
                    ui.label(t!("Titel"));
                    let field = ui.add(egui::TextEdit::singleline(title).desired_width(300.0));
                    first_focus(ui, &field);
                    ui.end_row();
                    ui.label(t!("Kurzname"));
                    ui.add(egui::TextEdit::singleline(name).desired_width(300.0)).on_hover_text(t!("Unter diesem Namen wird die Datei beim Exportieren vorgeschlagen."));
                    ui.end_row();
                });
                ui.add_space(10.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add_enabled(!name.trim().is_empty(), egui::Button::new(t!("Umbenennen"))).on_disabled_hover_text(t!("Der Kurzname fehlt.")).clicked() || (!name.trim().is_empty() && ui.input(|i| i.key_pressed(egui::Key::Enter))) {
                        self.actions.push(Action::RenameTree { id: *id, name: name.trim().to_string(), title: title.trim().to_string() });
                        keep = false;
                    }
                    if ui.button(t!("Abbrechen")).clicked() {
                        keep = false;
                    }
                });
            }
        });
        // A click beside the dialog does not close it: what was typed would be gone.
        if escape {
            keep = false;
        }
        // Back from the picker without a choice: what was typed about the new person is there.
        if !keep && self.dialog.is_none() && matches!(dialog, Dialog::Pick { target: PickTarget::Person(_), .. }) {
            if let Some((target, new)) = self.typed_person.take().filter(|_| !self.actions.iter().any(|a| matches!(a, Action::Picked { .. }))) {
                self.dialog = Some(Dialog::Person { target, new });
            }
        }
        // A dialog may have opened the next one (the person dialog opens the picker).
        if keep && self.dialog.is_none() {
            self.dialog = Some(dialog);
        }
    }

    /// Returns false when the dialog is done.
    fn person_dialog(&mut self, ui: &mut egui::Ui, target: &mut PersonTarget, new: &mut NewPerson) -> bool {
        let mut keep = true;
        ui.set_width(460.0);
        let Some(tree) = &self.tree else { return false };
        let title = match target {
            PersonTarget::Standalone => t!("Neue Person").to_string(),
            PersonTarget::Relative { anchor, relation, .. } => tf!("{} von {} hinzufügen", relation.label(), tree.person_name(anchor)),
            PersonTarget::Family { fam, as_child } => tf!("{} zur Familie {} hinzufügen", if *as_child { t!("Kind") } else { t!("Partner") }, tree.title(fam)),
        };
        ui.label(RichText::new(title).font(style::semibold(16.0)));
        ui.add_space(6.0);
        egui::Grid::new("person").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
            ui.label(t!("Vornamen"));
            let first = ui.add(egui::TextEdit::singleline(&mut new.given).desired_width(320.0));
            if ui.memory(|m| m.focused().is_none()) {
                first.request_focus();
            }
            ui.end_row();
            ui.label(t!("Nachname"));
            ui.add(egui::TextEdit::singleline(&mut new.surname).desired_width(320.0));
            ui.end_row();
            ui.label(t!("Geschlecht"));
            ui.horizontal(|ui| {
                for sex in [Sex::Male, Sex::Female, Sex::Other, Sex::Unknown] {
                    ui.radio_value(&mut new.sex, sex, sex.label());
                }
            });
            ui.end_row();
            ui.label(t!("Geburt"));
            ui.horizontal(|ui| {
                widgets::date_field(ui, &mut new.birth_date, 120.0);
                ui.add(egui::TextEdit::singleline(&mut new.birth_place).hint_text(t!("Ort")).desired_width(190.0));
            });
            ui.end_row();
            ui.label(t!("Tod"));
            ui.horizontal(|ui| {
                widgets::date_field(ui, &mut new.death_date, 120.0);
                ui.add(egui::TextEdit::singleline(&mut new.death_place).hint_text(t!("Ort")).desired_width(190.0));
            });
            ui.end_row();
        });
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if *target != PersonTarget::Standalone && ui.button(t!("Vorhandene Person wählen …")).on_hover_text(t!("Jemanden nehmen, der schon im Stammbaum ist")).clicked() {
                self.typed_person = Some((target.clone(), new.clone()));
                self.dialog = Some(Dialog::Pick { rtype: RecordType::Individual, target: PickTarget::Person(target.clone()), filter: String::new() });
                keep = false;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                if ui.button(t!("Anlegen")).clicked() || enter {
                    self.actions.push(Action::AddPerson { target: target.clone(), new: Some(new.clone()), existing: None });
                    keep = false;
                }
                if ui.button(t!("Abbrechen")).clicked() {
                    keep = false;
                }
            });
        });
        keep
    }

    fn pick_dialog(&mut self, ui: &mut egui::Ui, rtype: RecordType, target: &mut PickTarget, filter: &mut String) -> bool {
        let mut keep = true;
        ui.set_width(520.0);
        let Some(tree) = &self.tree else { return false };
        ui.label(RichText::new(tf!("{} wählen", rtype.label())).font(style::semibold(16.0)));
        ui.add_space(6.0);
        let field = ui.add(egui::TextEdit::singleline(filter).hint_text(t!("Name oder Kennung")).desired_width(f32::INFINITY));
        if ui.memory(|m| m.focused().is_none()) {
            field.request_focus();
        }
        let words: Vec<String> = crate::model::fold(filter).split_whitespace().map(str::to_string).collect();
        let mut shown = 0;
        let mut first: Option<String> = None;
        ui.add_space(4.0);
        egui::ScrollArea::vertical().max_height(360.0).auto_shrink([false, false]).show(ui, |ui| {
            ui.with_layout(Layout::top_down_justified(Align::LEFT), |ui| {
                for record in tree.of_type(rtype) {
                    let xref = record.xref();
                    let title = tree.title(xref);
                    let hay = format!("{} {}", crate::model::fold(&title), xref.to_lowercase());
                    if !words.iter().all(|w| hay.contains(w.as_str())) {
                        continue;
                    }
                    shown += 1;
                    if shown > 300 {
                        break;
                    }
                    first.get_or_insert_with(|| xref.to_string());
                    let extra = if rtype == RecordType::Individual { tree.lifespan(xref) } else { String::new() };
                    if ui.add(egui::Button::selectable(false, format!("{title}   {extra}   ({xref})"))).clicked() {
                        self.actions.push(Action::Picked { target: target.clone(), xref: xref.to_string() });
                        keep = false;
                    }
                }
                if shown == 0 {
                    ui.weak(t!("Nichts gefunden."));
                } else if shown > 300 {
                    ui.weak(t!("Weitere Treffer – bitte genauer suchen."));
                }
            });
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if matches!(target, PickTarget::Editor(_) | PickTarget::Draft | PickTarget::Cite { .. }) && rtype != RecordType::Individual && rtype != RecordType::Family {
                let label = tf!("Neu anlegen: {}", if filter.trim().is_empty() { rtype.label() } else { filter.trim() });
                if ui.button(widgets::shorten(&label, 48)).clicked() {
                    match self.create_titled(rtype, filter.trim()) {
                        Ok(xref) => self.actions.push(Action::Picked { target: target.clone(), xref }),
                        Err(e) => self.actions.push(Action::Error(e)),
                    }
                    keep = false;
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button(t!("Abbrechen")).clicked() {
                    keep = false;
                }
            });
        });
        if keep && field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            if let (Some(xref), 1) = (first, shown) {
                self.actions.push(Action::Picked { target: target.clone(), xref });
                keep = false;
            }
        }
        keep
    }

    /// Creates a source, archive, note or media object with a title.
    fn create_titled(&mut self, rtype: RecordType, title: &str) -> Result<String, String> {
        let Some(tree) = &mut self.tree else { return Err(t!("Kein Stammbaum geöffnet.").into()) };
        let title = title.to_string();
        edit::create_record(&self.store, tree, rtype, &tf!("{} angelegt", rtype.label()), |node, eol| {
            if title.is_empty() {
                return;
            }
            match rtype {
                RecordType::Source => {
                    node.add("TITL", &title, eol);
                }
                RecordType::Repository | RecordType::Submitter => {
                    node.add("NAME", &title, eol);
                }
                RecordType::Note => node.set_text(&title, eol),
                RecordType::Media => {
                    node.add("FILE", &title, eol);
                }
                _ => {}
            }
        })
        .map_err(|e| e.to_string())
    }

    // ----- actions -----

    fn run_actions(&mut self, ctx: &egui::Context) {
        for _ in 0..8 {
            if self.actions.is_empty() {
                break;
            }
            let actions = std::mem::take(&mut self.actions);
            // What was typed into the entry form is saved before anything else happens.
            self.sync();
            self.flush_form();
            for action in actions {
                self.run(ctx, action);
            }
            ctx.request_repaint();
        }
    }

    fn run(&mut self, ctx: &egui::Context, action: Action) {
        // Leaving a record with unsaved changes asks first.
        let leaves = matches!(action, Action::Go(_) | Action::Page(_) | Action::Edit(_) | Action::EditRaw(_) | Action::PersonDialog(_) | Action::ShowOnMap { .. } | Action::Back | Action::Forward | Action::OpenTree(_) | Action::Undo | Action::Redo | Action::Quit | Action::Delete(_) | Action::LoadDemo | Action::NewTree | Action::Import(_));
        if leaves && self.has_unsaved() {
            if matches!(&action, Action::Go(v) if *v == self.view) || matches!((&action, &self.view), (Action::Page(x), View::Record(y)) if x == y) {
                return;
            }
            self.dialog = Some(Dialog::Unsaved { then: Some(Box::new(action)) });
            return;
        }
        if self.drops_entry(&action) {
            if let Some((name, create)) = self.half_entered() {
                self.dialog = Some(Dialog::HalfEntered { name, create: Some(Box::new(create)), then: Some(Box::new(action)) });
                return;
            }
        }
        if matches!(action, Action::OpenTree(_) | Action::Quit | Action::LoadDemo | Action::NewTree | Action::Import(_)) {
            self.drop_fresh();
        }
        match action {
            Action::LeaveEntry => self.ws.draft = None,
            Action::DropEntry => self.ws.reset(),
            Action::Go(view) => {
                let view = match view {
                    // Persons live in the workspace; their own page is one click further.
                    View::Record(x) if self.tree.as_ref().is_some_and(|t| t.person(&x).is_some()) => View::Workspace(x),
                    View::Workspace(x) if self.tree.as_ref().is_none_or(|t| t.person(&x).is_none()) => View::Workspace(self.focus_person().unwrap_or_default()),
                    View::Chart(kind, x) if x.is_empty() => match self.focus_person() {
                        Some(x) => View::Chart(kind, x),
                        None => {
                            self.info(t!("Der Stammbaum enthält noch keine Person."));
                            return;
                        }
                    },
                    View::Print(kind, x) if x.is_empty() => match self.focus_person() {
                        Some(x) => View::Print(kind, x),
                        None => {
                            self.info(t!("Der Stammbaum enthält noch keine Person."));
                            return;
                        }
                    },
                    v => v,
                };
                self.set_view(view);
            }
            Action::Page(xref) => self.set_view(View::Record(xref)),
            Action::Select(xref) => {
                // In a chart the person is shown next to it; the tree shows who is in it.
                let here = match self.view {
                    View::Workspace(_) => self.ws.shows(&xref),
                    _ => self.has_details(),
                };
                if here {
                    self.ws.reset();
                    self.ws.selected = Some(xref.clone());
                    self.remember_person(&xref);
                } else {
                    self.set_view(View::Workspace(xref));
                }
            }
            Action::Flush => {}
            Action::SetSticky(source) => {
                if let Some(tree) = &self.tree {
                    let _ = self.store.set_setting(&format!("sticky_{}", tree.info.id), source.as_deref().unwrap_or(""));
                }
                self.ws.sticky = source;
            }
            Action::Cite { record, tag, nth, source } => self.cite(&record, &tag, nth, &source),
            Action::MarkDead(person) => self.mark_dead(&person),
            Action::Uncite { record, tag, nth, citation } => self.uncite(&record, &tag, nth, citation),
            Action::DraftSource(source) => {
                if let Some(draft) = &mut self.ws.draft {
                    draft.new.source = Some(source);
                }
            }
            Action::FoldDetails(folded) => {
                self.ws.folded = folded;
                self.refit();
                let _ = self.store.set_setting("details_folded", if folded { "1" } else { "0" });
            }
            Action::EditRaw(xref) => {
                self.set_view(View::Record(xref));
                self.show_raw = true;
            }
            Action::RemoveFact { record, tag, nth } => self.remove_fact(&record, &tag, nth),
            Action::AddChild { anchor, family } => self.add_child(&anchor, family),
            Action::Back => {
                if let Some(view) = self.back.pop() {
                    let old = std::mem::replace(&mut self.view, view);
                    self.forward.push(old);
                    self.entered_view();
                }
            }
            Action::Forward => {
                if let Some(view) = self.forward.pop() {
                    let old = std::mem::replace(&mut self.view, view);
                    self.back.push(old);
                    self.entered_view();
                }
            }
            Action::OpenTree(id) => {
                self.open_tree(id);
                self.view = View::Home;
            }
            Action::ImportDialog => {
                if let Some(path) = rfd::FileDialog::new().set_title(t!("GEDCOM-Datei importieren")).add_filter("GEDCOM", &["ged", "gedcom", "GED"]).add_filter(t!("Alle Dateien"), &["*"]).pick_file() {
                    self.actions.push(Action::Import(path));
                }
            }
            Action::Import(path) => self.import(&path, false),
            Action::ImportAgain(path) => self.import(&path, true),
            Action::LoadDemo => self.load_demo(),
            Action::NewTree => match self.store.create_tree(t!("Neuer Stammbaum"), &self.free_title(t!("Neuer Stammbaum"))) {
                Ok(id) => {
                    self.open_tree(id);
                    self.view = View::Home;
                    self.info(t!("Leerer Stammbaum angelegt."));
                }
                Err(e) => self.error(e.to_string()),
            },
            Action::ExportDialog { tree, utf8 } => {
                let name = self.trees.iter().find(|t| t.id == tree).map(|t| t.name.clone()).unwrap_or_else(|| "stammbaum".into());
                if let Some(path) = rfd::FileDialog::new().set_title(t!("GEDCOM-Datei exportieren")).set_file_name(trees::export_name(&name)).add_filter("GEDCOM", &["ged"]).save_file() {
                    self.actions.push(Action::Export { tree, utf8, path });
                }
            }
            Action::Export { tree, utf8, path } => self.export(tree, utf8, &path),
            Action::RenameTree { id, name, title } => match self.store.rename_tree(id, &name, if title.is_empty() { &name } else { &title }) {
                Ok(()) => {
                    self.trees = self.store.trees().unwrap_or_default();
                    if let Some(tree) = &mut self.tree {
                        if let Some(info) = self.trees.iter().find(|t| t.id == tree.info.id) {
                            tree.info = info.clone();
                        }
                    }
                }
                Err(e) => self.error(e.to_string()),
            },
            Action::MediaDirDialog(id) => {
                if let Some(dir) = rfd::FileDialog::new().set_title(t!("Ordner mit den Mediendateien")).pick_folder() {
                    match self.store.set_media_dir(id, &dir.to_string_lossy()) {
                        Ok(()) => {
                            self.trees = self.store.trees().unwrap_or_default();
                            if let Some(tree) = &mut self.tree {
                                if tree.info.id == id {
                                    tree.info.media_dir = dir.to_string_lossy().into_owned();
                                }
                            }
                            self.epoch += 1;
                        }
                        Err(e) => self.error(e.to_string()),
                    }
                }
            }
            Action::DeleteTree(id) => match self.store.delete_tree(id) {
                Ok(()) => {
                    self.trees = self.store.trees().unwrap_or_default();
                    if self.tree.as_ref().is_some_and(|t| t.info.id == id) {
                        self.tree = None;
                        self.epoch += 1;
                        if let Some(first) = self.trees.first().map(|t| t.id) {
                            self.open_tree(first);
                        }
                        self.view = View::Trees;
                    }
                    self.info(t!("Stammbaum gelöscht."));
                }
                Err(e) => self.error(e.to_string()),
            },
            Action::Edit(xref) => {
                if let Some(record) = self.tree.as_ref().and_then(|t| t.get(&xref)) {
                    self.editor = Some(editor::Editor::new(record));
                    self.show_raw = false;
                    self.raw = None;
                }
            }
            Action::SaveEdit => self.save_editor(),
            Action::CancelEdit => {
                self.editor = None;
                self.raw = None;
                if self.drop_fresh() {
                    self.view = self.back.pop().unwrap_or(View::Home);
                    self.entered_view();
                }
            }
            Action::SaveAnd(then) => {
                if self.show_raw && self.raw.is_some() {
                    self.save_raw();
                } else {
                    self.save_editor();
                }
                // With a mistake in it the record stays open, with the message.
                if !self.has_unsaved() {
                    self.actions.extend(then.map(|a| *a));
                }
            }
            Action::SaveRaw => self.save_raw(),
            Action::SaveOver => self.save_over(),
            Action::NewRecord(rtype) => {
                if rtype == RecordType::Individual {
                    self.actions.push(Action::PersonDialog(PersonTarget::Standalone));
                } else {
                    match self.create_titled(rtype, "") {
                        Ok(xref) => {
                            self.set_view(View::Record(xref.clone()));
                            self.fresh = self.tree.as_ref().map(|t| (xref.clone(), t.revision));
                            // Partners and children of a family are added on its page.
                            if rtype != RecordType::Family {
                                self.actions.push(Action::Edit(xref));
                            }
                        }
                        Err(e) => self.error(e),
                    }
                }
            }
            Action::Delete(xref) => {
                let Some(tree) = &mut self.tree else { return };
                let title = tree.title(&xref);
                let rtype = tree.get(&xref).map(|r| r.rtype);
                let result = edit::delete_record(&self.store, tree, &xref);
                let gone = |v: &View, tree: &Tree| matches!(v, View::Record(x) | View::Chart(_, x) | View::Workspace(x) if tree.get(x).is_none());
                match result {
                    Ok(_) => {
                        if gone(&self.view, tree) {
                            self.view = rtype.map(View::List).unwrap_or(View::Home);
                        }
                        self.back.retain(|v| !gone(v, tree));
                        self.forward.clear();
                        self.info(tf!("{title} gelöscht. Mit „Rückgängig“ lässt sich das zurücknehmen."));
                    }
                    Err(e) => self.error(e.to_string()),
                }
            }
            Action::PersonDialog(target) => self.start_person(target),
            Action::AddPerson { target, new, existing } => self.add_person(target, new, existing),
            Action::Unlink { fam, person } => {
                let Some(tree) = &mut self.tree else { return };
                let name = tree.person_name(&person);
                match edit::unlink_from_family(&self.store, tree, &fam, &person) {
                    Ok(_) => {
                        if matches!(&self.view, View::Record(x) if tree.get(x).is_none()) {
                            self.view = View::Record(person);
                        }
                        self.info(tf!("{name} aus der Familie gelöst."));
                    }
                    Err(e) => self.error(e.to_string()),
                }
            }
            Action::SortChildren(fam) => {
                let Some(tree) = &mut self.tree else { return };
                match edit::sort_children(&self.store, tree, &fam) {
                    Ok(true) => self.info(t!("Kinder nach Geburtsdatum sortiert.")),
                    Ok(false) => self.info(t!("Die Kinder stehen schon in der Reihenfolge ihrer Geburt.")),
                    Err(e) => self.error(e.to_string()),
                }
            }
            Action::Merge { keep, drop } => {
                let Some(tree) = &mut self.tree else { return };
                match edit::merge_records(&self.store, tree, &keep, &drop) {
                    Ok(_) => {
                        self.back.retain(|v| !matches!(v, View::Record(x) | View::Chart(_, x) | View::Workspace(x) if *x == drop));
                        if matches!(&self.view, View::Workspace(x) if *x == drop) {
                            self.view = View::Workspace(keep);
                        }
                        self.forward.clear();
                        self.info(t!("Datensätze zusammengeführt."));
                    }
                    Err(e) => self.error(e.to_string()),
                }
            }
            Action::Undo | Action::Redo => {
                let Some(tree) = &mut self.tree else { return };
                let undo = matches!(action, Action::Undo);
                let result = if undo { self.store.undo_tree(tree) } else { self.store.redo_tree(tree) };
                match result {
                    Ok(Some(label)) => {
                        self.reload();
                        self.ws.reset();
                        self.leave_missing();
                        self.info(format!("{}: {label}", if undo { t!("Rückgängig gemacht") } else { t!("Wiederholt") }));
                    }
                    Ok(None) => {}
                    Err(e) => self.error(e.to_string()),
                }
            }
            Action::Pick { rtype, target } => self.dialog = Some(Dialog::Pick { rtype, target, filter: String::new() }),
            Action::Picked { target, xref } => match target {
                PickTarget::Editor(path) => {
                    if let Some(editor) = &mut self.editor {
                        editor.set_pointer(&path, &xref);
                    }
                }
                PickTarget::RelationA => self.relation.0 = Some(xref),
                PickTarget::RelationB => self.relation.1 = Some(xref),
                PickTarget::ChartRoot => {
                    match self.view {
                        View::Chart(kind, _) => self.set_view(View::Chart(kind, xref)),
                        View::Print(kind, _) => self.set_view(View::Print(kind, xref)),
                        _ => {}
                    }
                }
                PickTarget::Person(target) => self.add_person(target, None, Some(xref)),
                PickTarget::Draft => self.actions.push(Action::DraftSource(xref)),
                PickTarget::Cite { record, tag, nth } => self.actions.push(Action::Cite { record, tag, nth, source: xref }),
            },
            Action::SetLocation { path, coords } => match self.store.set_location(&path, coords) {
                Ok(_) => {
                    self.epoch += 1;
                    self.info(if coords.is_some() { t!("Koordinaten gesichert.") } else { t!("Koordinaten entfernt.") });
                }
                Err(e) => self.error(e.to_string()),
            },
            Action::SetLocations(places) => self.set_locations(places),
            Action::Geocode(places) => self.start_geocode(places, ctx),
            Action::ShowOnMap { lon, lat } => {
                self.map.show(lon, lat);
                self.set_view(View::Map);
            }
            Action::ImportPlacesDialog => {
                if let Some(path) = rfd::FileDialog::new().set_title(t!("Ortsliste importieren")).add_filter("CSV", &["csv"]).pick_file() {
                    match std::fs::read(&path) {
                        Ok(bytes) => self.import_places(&crate::encoding::decode(&bytes).text),
                        Err(e) => self.error(tf!("Die Datei konnte nicht gelesen werden: {e}")),
                    }
                }
            }
            Action::ExportPlacesDialog => {
                if let Some(path) = rfd::FileDialog::new().set_title(t!("Ortsliste exportieren")).set_file_name("orte.csv").add_filter("CSV", &["csv"]).save_file() {
                    let result = self.store.locations().map_err(|e| e.to_string()).and_then(|rows| trees::write_file(&path, crate::places::to_csv(&rows).as_bytes()));
                    match result {
                        Ok(()) => self.info(tf!("Ortsliste gesichert: {}", path.display())),
                        Err(e) => self.error(e),
                    }
                }
            }
            Action::ExportChart(format) => self.export_chart(format),
            Action::ExportPrint(kind, format) => self.export_print(kind, format),
            Action::PrintSheet => self.print_sheet(),
            Action::ShowUpdate => self.show_update(),
            Action::ShowConnect => self.dialog = Some(Dialog::Connect(Default::default())),
            Action::InstallUpdate => self.install_update(ctx),
            Action::Confirm { title, text, button, then } => self.dialog = Some(Dialog::Confirm { title, text, button, then: Some(then) }),
            Action::Info(text) => self.info(text),
            Action::Error(text) => self.error(text),
            Action::Quit => {
                self.closing = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    fn add_person(&mut self, target: PersonTarget, new: Option<NewPerson>, existing: Option<String>) {
        let source = self.sticky_source();
        // In the form next to the tree the source can be chosen or taken away.
        let from_form = self.ws.draft.as_ref().is_some_and(|d| d.target == target);
        let new = new.map(|n| if from_form { n } else { NewPerson { source, ..n } });
        let Some(tree) = &mut self.tree else { return };
        let store = &self.store;
        let result: Result<(String, bool), String> = (|| match &target {
            PersonTarget::Standalone => {
                let new = new.as_ref().ok_or(t!("Keine Angaben."))?;
                edit::create_person(store, tree, new).map(|x| (x, true)).map_err(|e| e.to_string())
            }
            PersonTarget::Relative { anchor, relation, family } => {
                let who = match (&new, &existing) {
                    (_, Some(x)) => Who::Existing(x),
                    (Some(n), None) => Who::New(n),
                    _ => return Err(t!("Keine Angaben.").into()),
                };
                edit::add_relative(store, tree, anchor, *relation, who, family.as_deref()).map(|x| (x, false)).map_err(|e| e.to_string())
            }
            PersonTarget::Family { fam, as_child } => {
                let person = match (&new, &existing) {
                    (_, Some(x)) => x.clone(),
                    (Some(n), None) => edit::create_person(store, tree, n).map_err(|e| e.to_string())?,
                    _ => return Err(t!("Keine Angaben.").into()),
                };
                if let Err(e) = edit::join_family(store, tree, fam, &person, *as_child) {
                    // Nobody stays behind without a family.
                    if existing.is_none() {
                        let _ = store.undo_tree(tree);
                    }
                    return Err(e.to_string());
                }
                Ok((person, false))
            }
        })();
        match result {
            Ok((xref, open)) => {
                let name = self.tree.as_ref().map(|t| t.person_name(&xref)).unwrap_or_default();
                self.info(if existing.is_some() { tf!("{name} verknüpft.") } else { tf!("{name} angelegt.") });
                if self.has_details() {
                    // Go on with the new person: its fields next to the tree or the chart.
                    self.ws.reset();
                    if open {
                        self.set_view(View::Workspace(xref));
                    } else {
                        self.ws.selected = Some(xref.clone());
                        self.remember_person(&xref);
                    }
                } else if open {
                    self.set_view(View::Workspace(xref));
                }
            }
            Err(e) => self.error(e),
        }
    }

    fn script_request(&mut self, ctx: &egui::Context, request: script::Request) {
        use script::Request;
        match request {
            Request::Quit => {
                self.closing = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Request::Shot(path) => ctx.request_screenshot(move |img| script::save_png(&path, &img)),
            Request::Tree(name) => {
                if let Some(id) = self.trees.iter().find(|t| t.name == name || t.title == name).map(|t| t.id) {
                    self.actions.push(Action::OpenTree(id));
                }
            }
            Request::Go(view) => {
                let (name, arg) = view.split_once(':').unwrap_or((view.as_str(), ""));
                let arg = arg.to_string();
                let view = match name {
                    "home" => View::Home,
                    "trees" => View::Trees,
                    "persons" => View::List(RecordType::Individual),
                    "families" => View::List(RecordType::Family),
                    "sources" => View::List(RecordType::Source),
                    "repos" => View::List(RecordType::Repository),
                    "notes" => View::List(RecordType::Note),
                    "media" => View::List(RecordType::Media),
                    "places" => View::Places,
                    "map" => View::Map,
                    "stats" => View::Stats,
                    "calendar" => View::Calendar,
                    "checks" => View::Checks,
                    "duplicates" => View::Duplicates,
                    "changes" => View::Changes,
                    "work" => View::Workspace(arg),
                    "record" => {
                        self.actions.push(Action::Page(arg));
                        return;
                    }
                    "ancestors" => View::Chart(ChartKind::Ancestors, arg),
                    "descendants" => View::Chart(ChartKind::Descendants, arg),
                    "fan" => View::Chart(ChartKind::Fan, arg),
                    "timefan" => {
                        self.chart.time = true;
                        View::Chart(ChartKind::Fan, arg)
                    }
                    "compact" => View::Chart(ChartKind::Compact, arg),
                    "engraving" => View::Print(PrintKind::Engraving, arg),
                    "oldmap" => View::Print(PrintKind::OldMap, arg),
                    "lebenswelt" => View::Chart(ChartKind::Lebenswelt, arg),
                    // "age:30" and "lwyear:1900" set the point in time of the Lebenswelt.
                    "age" => {
                        self.lebenswelt.options.when = crate::lebenswelt::When::Age(arg.parse().unwrap_or(crate::lebenswelt::DEFAULT_AGE));
                        return;
                    }
                    "lwyear" => {
                        self.lebenswelt.options.when = crate::lebenswelt::When::Year(arg.parse().unwrap_or(1900));
                        return;
                    }
                    "geomap" => {
                        self.geomap.all = false;
                        View::Chart(ChartKind::GeoMap, arg)
                    }
                    "geomap-all" => {
                        self.geomap.all = true;
                        View::Chart(ChartKind::GeoMap, arg)
                    }
                    // "year:1850" sets the year of the GeoMap, "play:" starts it.
                    "year" => {
                        self.geomap.t = arg.parse().unwrap_or(self.geomap.t);
                        return;
                    }
                    "play" => {
                        self.geomap.playing = !self.geomap.playing;
                        return;
                    }
                    "relation" => {
                        if let Some((a, b)) = arg.split_once(':') {
                            self.relation = (Some(a.to_string()), Some(b.to_string()));
                        }
                        View::Relation
                    }
                    "search" => {
                        self.search = arg;
                        View::Search
                    }
                    "import" => {
                        self.actions.push(Action::Import(PathBuf::from(arg)));
                        return;
                    }
                    "export" => {
                        if let Some(id) = self.tree.as_ref().map(|t| t.info.id) {
                            self.actions.push(Action::Export { tree: id, utf8: false, path: PathBuf::from(arg) });
                        }
                        return;
                    }
                    "print" => {
                        self.actions.push(Action::PrintSheet);
                        return;
                    }
                    "demo" => {
                        self.actions.push(Action::LoadDemo);
                        return;
                    }
                    "edit" => {
                        self.actions.push(Action::Page(arg.clone()));
                        self.actions.push(Action::Edit(arg));
                        return;
                    }
                    "undo" => {
                        self.actions.push(Action::Undo);
                        return;
                    }
                    "onlinemap" => {
                        self.map.set_online(&self.store, arg == "1");
                        return;
                    }
                    _ => return,
                };
                self.actions.push(Action::Go(view));
            }
        }
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // A test script runs even while the window is covered by others.
        if self.script.is_some() {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaintWhileHidden);
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.frame(ui);
    }

    fn on_exit(&mut self) {
        // What is still in a field of the entry form is not lost when the app is closed.
        self.flush_form();
        self.drop_fresh();
        // "Quit" in the menu does not ask. Saved is better than lost: it can be undone.
        if self.has_unsaved() {
            self.save_over();
        }
        self.restart_if_updated();
    }

    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        if let Some(script) = &mut self.script {
            if let Some(request) = script.tick(ctx, raw_input) {
                self.script_requests.push(request);
            }
        }
    }
}

/// How long after a click that led to another view the next click is ignored there.
const SECOND_CLICK_SECONDS: f64 = 0.4;

/// Gives a dialog that was just opened its first field or button for the keyboard.
fn first_focus(ui: &egui::Ui, response: &egui::Response) {
    if ui.memory(|m| m.focused().is_none()) {
        response.request_focus();
    }
}

/// What is behind an entry of the side bar.
fn view_help(view: &View) -> &'static str {
    match view {
        View::Workspace(_) => t!("Die Familie rund um eine Person, daneben ihre Felder. Hier wird eingegeben."),
        View::Home => t!("Zahlen, letzte Änderungen und Jahrestage auf einen Blick"),
        View::Trees => t!("Importieren, exportieren, umbenennen, löschen und Einstellungen"),
        View::List(RecordType::Individual) => t!("Alle Personen als Liste zum Sortieren und Filtern"),
        View::List(RecordType::Family) => t!("Alle Paare mit Heirat und Zahl der Kinder"),
        View::List(RecordType::Source) => t!("Woher die Angaben stammen: Kirchenbücher, Urkunden, Bücher"),
        View::List(RecordType::Repository) => t!("Wo die Quellen liegen: Pfarren, Archive, Bibliotheken"),
        View::List(RecordType::Note) => t!("Notizen, die mehrere Personen oder Familien gemeinsam verwenden können"),
        View::List(RecordType::Media) => t!("Fotos und Dokumente, auf die der Stammbaum verweist"),
        View::List(_) => t!("Alle Datensätze dieser Art"),
        View::Chart(ChartKind::Ancestors, _) => t!("Eltern, Großeltern und weiter zurück, von links nach rechts"),
        View::Chart(ChartKind::Compact, _) => t!("Fünf Generationen Vorfahren auf einem Blatt"),
        View::Chart(ChartKind::Descendants, _) => t!("Kinder, Enkel und deren Nachkommen"),
        View::Chart(ChartKind::Fan, _) => t!("Die Vorfahren in Ringen um die Person, auf Wunsch mit der Zeit als Abstand"),
        View::Chart(ChartKind::GeoMap, _) => t!("Spielt auf der Karte ab, wo die Familie im Lauf der Zeit gelebt hat"),
        View::Chart(ChartKind::Lebenswelt, _) => t!("Wer um eine Person lebte, als sie so und so alt war"),
        View::Relation => t!("Wie zwei Personen miteinander verwandt sind"),
        View::Print(PrintKind::Engraving, _) => t!("Ein verzierter Stammbaum zum Drucken, auch in Plakatgröße"),
        View::Print(PrintKind::OldMap, _) => t!("Die Orte der Vorfahren auf einer Landkarte im alten Stil, zum Drucken"),
        View::Places => t!("Alle Orte des Stammbaums und ihre Koordinaten"),
        View::Map => t!("Die Orte des Stammbaums auf der Karte"),
        View::Stats => t!("Häufige Namen, Lebensalter, Geburten je Jahrhundert und mehr"),
        View::Calendar => t!("Geburtstage, Hochzeitstage und Todestage nach Monaten"),
        View::Checks => t!("Sucht Widersprüche, etwa einen Tod vor der Geburt"),
        View::Duplicates => t!("Sucht Personen, die vielleicht doppelt eingetragen sind"),
        View::Changes => t!("Wer wann was geändert hat, zum Nachsehen"),
        View::Record(_) | View::Search => "",
    }
}

/// Opens the database and shows the window.
/// Runs the window. Started from the Finder nobody sees the error channel: a problem is
/// also shown in a dialog of the system.
pub fn run() -> Result<(), String> {
    run_window().inspect_err(|message| {
        rfd::MessageDialog::new().set_level(rfd::MessageLevel::Error).set_title("TreeCraft").set_description(message).show();
    })
}

fn run_window() -> Result<(), String> {
    let path = crate::store::database_path();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| tf!("Der Datenordner {} konnte nicht angelegt werden: {e}", dir.display()))?;
    }
    crate::i18n::set_lang(crate::i18n::chosen(None));
    let store = Store::open(&path).map_err(|e| tf!("Die Datenbank {} konnte nicht geöffnet werden: {e}", path.display()))?;
    crate::i18n::set_lang(crate::i18n::chosen(store.setting(crate::i18n::SETTING).as_deref()));
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../../assets/icon.png")).ok();
    let mut viewport = egui::ViewportBuilder::default().with_title("TreeCraft").with_inner_size([1320.0, 860.0]).with_min_inner_size([980.0, 600.0]);
    if let Some(icon) = icon {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    eframe::run_native("TreeCraft", options, Box::new(move |cc| {
        let mut app = App::new(&cc.egui_ctx, store);
        app.first_update_check(&cc.egui_ctx);
        Ok(Box::new(app))
    })).map_err(|e| e.to_string())
}
