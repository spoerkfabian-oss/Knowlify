//! The window's state: open notes, search results, and everything an [`Action`] does.

mod extract;
mod inserts;
mod pens;
mod tidy;

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::mpsc::{self, TryRecvError};
use std::sync::Arc;
use std::time::Duration;

use knowlify_core::document::Document;
use knowlify_core::ink::{Id, InkError, Media, Notebook, A4_WIDTH};
use knowlify_core::path::{NoteKind, NotePath};
use knowlify_core::samsung::Losses;
use knowlify_core::settings::Language;
use knowlify_core::vault::{ReadError, SaveError};
use trace_client::{frame_mark, zone};

use crate::claude::{self, Claude};
use crate::devices;
use crate::folders;
use crate::insert::Source;
use crate::lang::{self, tr};
use crate::large::{self, Rows};
use crate::lasso::{Choice, LassoStep};
use crate::marks::{AllMarks, Marks};
use crate::monitor;
use crate::own_folder;
use crate::pen_case::{Drawing, PenCase};
use crate::pictures::Pictures;
use crate::previews::Previews;
use crate::samsung_file;
use crate::sorting::Sorting;
use crate::view;
use crate::worker::{Command, Listed, Reply, Worker};

pub use pens::{OpenPen, PageStep, PenMove, TextStep};
pub use tidy::{Asked, Bin, Question, TidyStep};

/// Seconds after the last edit until a note is saved by itself.
const AUTOSAVE_AFTER: f64 = 2.0;

/// Shown when the background thread is gone (a bug; the text is still in memory).
const WORKER_LOST: &str =
    "The background part of Knowlify stopped. Press F5 to restart it, then try again.";

/// Called with the rendered window when a screenshot was asked for.
pub type ScreenshotDone = Box<dyn FnOnce(Arc<egui::ColorImage>) + Send>;

/// Everything the user can ask for.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// Choose a vault folder in the system's dialog.
    PickFolder,
    /// Look for changes on disk.
    Refresh,
    /// Search for this text.
    Search(String),
    /// Show this folder (empty = the outermost ones); `None` = all notes.
    ShowFolder(Option<String>),
    /// Speak this language; `None` = that of the system.
    Speak(Option<Language>),
    /// Show the notes in this order.
    Sort(Sorting),
    /// Keep this note at the top, or no longer.
    Pin(NotePath),
    /// Give this folder a colour; `None` = the usual one.
    ColorFolder(String, Option<[u8; 3]>),
    /// Show what is inside of this folder in the tree, or no longer.
    ToggleFolder(String),
    /// Show only the signs at the side, or also names and folders.
    ToggleSide,
    /// Show all pages of a pen note small at its side, or no longer.
    ToggleStrip,
    /// Scroll to this page.
    GoToPage(Id),
    /// Give a pen note the whole screen, or no longer.
    FullScreen(bool),
    /// Leave the shown note and go back to the tiles.
    Home,
    /// Show a note.
    Open(NotePath),
    /// The text of the shown note is now this.
    Edit(String),
    /// Take back the last change.
    Undo,
    /// Do the last undone change again.
    Redo,
    /// Save the shown note now (also: try again after a failure).
    Save,
    /// Take this into the hand.
    PickPen(PenCase),
    /// The pointer does something on the shown pen note.
    Draw(PenMove),
    /// Type text on the shown pen note.
    Type(TextStep),
    /// Put pictures or PDFs into the shown pen note: on or behind this page, with the middle there.
    Insert(Source, Id, [i32; 2]),
    /// Do something with what the lasso chose.
    Lasso(LassoStep),
    /// Change this page of the shown pen note, or its paper.
    Page(Id, PageStep),
    /// Make a note of these characters of the shown one and put a link in their place.
    Extract(std::ops::Range<usize>),
    /// Rename, move or delete something, or show the bin.
    Tidy(TidyStep),
    /// Ask for the name of a new note of this kind.
    NewNote(NoteKind),
    /// The typed name of the new note.
    NewNoteName(String),
    /// Create the new note.
    CreateNote,
    /// Do not create a note.
    CancelNewNote,
    /// Problem: write my text beside the original as a copy, then show the file's text.
    SaveAsCopy,
    /// Conflict: show the file's text instead of mine.
    UseDiskVersion,
    /// Conflict: replace the file by my text.
    Overwrite,
    /// Deleted file: write it again.
    WriteAgain,
    /// Deleted file: close the note; asks first if text would be lost.
    CloseNote,
    /// Close the note and give up its unsaved text.
    CloseAnyway,
    /// Keep the note open.
    CloseCancel,
    /// Leaving: try to save everything again.
    LeaveRetry,
    /// Leaving: go without saving.
    LeaveAnyway,
    /// Stay.
    LeaveCancel,
    /// Ask whether Claude Code may use the notes.
    ShowClaude,
    /// Connect Claude Code.
    ConnectClaude,
    /// Close the window about Claude Code.
    CloseClaude,
    /// Show the settings.
    ShowSettings,
    /// Close the settings.
    CloseSettings,
    /// Show the page about the other devices.
    ShowDevices,
    /// Close it.
    CloseDevices,
    /// What is being typed there: the code and the address.
    DevicesTyped(String, String),
    /// Something about the other devices.
    Devices(devices::Ask),
    /// Whether Timesaver may watch how fast Knowlify works.
    Monitor(bool),
    /// Choose Samsung Notes files to import.
    PickImport,
    /// Import these files.
    Import(Vec<PathBuf>),
    /// Close the report about the import.
    CloseImport,
    /// Save the shown pen note as a Samsung Notes file.
    SaveForSamsung,
    /// Close the window about that file.
    CloseSamsungFile,
}

/// Why a note is not saved by itself at the moment. The user decides.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// Another program changed the file; its content.
    Changed(Arc<[u8]>),
    /// The file is gone.
    Missing,
    /// Saving failed; the reason.
    Failed(String),
}

/// A note in memory.
pub struct OpenNote {
    /// Its text.
    pub doc: Document,
    /// A save is on its way.
    pub saving: bool,
    /// What the user has to decide.
    pub problem: Option<Problem>,
    /// The rows of a very large text.
    pub rows: RefCell<Rows>,
    last_edit: f64,
}

impl OpenNote {
    fn new(doc: Document) -> Self {
        OpenNote {
            doc,
            saving: false,
            problem: None,
            rows: RefCell::default(),
            last_edit: 0.0,
        }
    }

    /// Whether closing the note now could lose text. If its file is gone, this is the last copy.
    fn has_unsaved(&self) -> bool {
        self.saving || self.doc.is_dirty() || matches!(self.problem, Some(Problem::Missing))
    }
}

/// The question for a new note's name.
#[derive(Debug)]
pub struct NewNote {
    /// Text or handwriting.
    pub kind: NoteKind,
    /// What was typed.
    pub name: String,
    /// Why it did not work.
    pub error: Option<String>,
}

/// An import from Samsung Notes.
#[derive(Debug, Default)]
pub struct Import {
    /// Files whose turn is still to come. Only one at a time goes to the worker, so that saving a
    /// note never waits for all of them.
    queue: VecDeque<PathBuf>,
    /// The worker is busy with a file.
    running: bool,
    /// The new notes, with what is missing in each.
    pub done: Vec<(NotePath, Losses)>,
    /// Files that could not be imported, with the reason.
    pub failed: Vec<(String, String)>,
}

impl Import {
    /// How many files are not done yet.
    pub fn waiting(&self) -> usize {
        self.queue.len() + usize::from(self.running)
    }
}

/// The page about the other devices.
#[derive(Debug, Default)]
pub struct DevicesPage {
    /// The code of the other device, as far as it is typed.
    pub code: String,
    /// Its address, if it is not found by itself.
    pub address: String,
}

/// What happens once every note is saved.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Leaving {
    Quit,
    ToVault(PathBuf),
}

struct Screenshot {
    /// Frames drawn since everything was loaded.
    settled: u32,
    done: ScreenshotDone,
}

/// The window's state.
pub struct App {
    pub(crate) vault: Option<PathBuf>,
    worker: Option<Worker>,
    pub(crate) notes: HashMap<NotePath, OpenNote>,
    /// The shown note; always in `notes`.
    pub(crate) current: Option<NotePath>,
    /// Pen notes in memory: the shown one and those that are not saved yet.
    pub(crate) pens: HashMap<NotePath, OpenPen>,
    /// The pen note shown while there is no `current`; always in `pens`.
    pub(crate) pen: Option<NotePath>,
    pub(crate) pen_case: PenCase,
    /// The pen case is not remembered yet.
    are_pens_new: bool,
    /// The order of the notes.
    pub(crate) sorting: Sorting,
    /// The language the user chose; `None` = that of the system.
    pub(crate) language: Option<Language>,
    /// Pinned notes and colours of folders in this vault.
    pub marks: Marks,
    /// Those of every vault.
    all_marks: AllMarks,
    /// What the pointer is doing on it.
    pub(crate) drawing: Option<Drawing>,
    /// What the lasso chose on the shown pen note.
    pub(crate) choice: Option<Choice>,
    /// What was copied with the lasso, also from another note.
    pub(crate) clip: Option<pens::Copied>,
    /// A page of it that the view should scroll to once.
    pub(crate) wanted_page: Cell<Option<Id>>,
    /// Its pictures. The view asks for those it draws.
    pub(crate) pictures: RefCell<Pictures>,
    /// The note that will be shown once it is read.
    loading: Option<NotePath>,
    pub(crate) search: String,
    found: Vec<Listed>,
    /// Those of `found` that are in the chosen folder, in the order of the tiles.
    pub(crate) listed: Vec<Listed>,
    /// The chosen folder (empty = the outermost ones); `None` = all notes.
    pub(crate) folder: Option<String>,
    /// Those that show in the tree what is inside of them.
    pub(crate) open_folders: BTreeSet<String>,
    /// The side shows names and folders, not only signs.
    pub(crate) is_side_open: bool,
    /// All pages of a pen note are shown small at its side.
    pub(crate) has_strip: bool,
    /// A pen note has the whole screen.
    pub(crate) is_full: bool,
    /// Every folder with its number of notes.
    pub(crate) folders: BTreeMap<String, usize>,
    /// How many notes there are.
    pub(crate) all: usize,
    /// What is on the tiles. The view asks for those it draws.
    pub(crate) previews: RefCell<Previews>,
    /// Files that could not be read, once the first scan is through.
    pub(crate) scanned: Option<usize>,
    pub(crate) notice: Option<String>,
    pub(crate) new_note: Option<NewNote>,
    /// A note on its way out of another one.
    extract: Option<extract::Extract>,
    /// A question about renaming, moving or deleting.
    pub(crate) asked: Option<Asked>,
    /// The bin is shown instead of the tiles.
    pub(crate) bin: Option<Bin>,
    /// The user has to confirm that this note's unsaved text is given up.
    pub(crate) confirm_close: Option<NotePath>,
    leaving: Option<Leaving>,
    may_quit: bool,
    /// Where the text cursor belongs after undo or redo.
    pub(crate) cursor: Option<usize>,
    /// The window about Claude Code.
    pub(crate) claude: Option<Claude>,
    /// The settings are shown.
    pub(crate) show_settings: bool,
    /// The page about the other devices.
    pub(crate) devices_page: Option<DevicesPage>,
    /// How it stands with them; `None` = not known (yet).
    pub(crate) devices: Option<devices::State>,
    connecting: Option<mpsc::Receiver<Result<(), String>>>,
    pub(crate) import: Option<Import>,
    import_picker: Option<mpsc::Receiver<Vec<PathBuf>>>,
    /// A Samsung Notes file is being saved; what to tell the user then.
    samsung_file: Option<mpsc::Receiver<Option<String>>>,
    /// Pictures and PDFs that are being read.
    inserting: Vec<inserts::Inserting>,
    /// How saving it went.
    pub(crate) samsung_report: Option<String>,
    picker: Option<mpsc::Receiver<Option<Result<PathBuf, &'static str>>>>,
    /// Folder for settings; `None` = remember nothing.
    settings: Option<PathBuf>,
    screenshot: Option<Screenshot>,
    ctx: egui::Context,
}

impl App {
    /// A window without a vault. `settings` is the folder where the last vault is remembered.
    pub fn new(ctx: egui::Context, settings: Option<PathBuf>) -> Self {
        App {
            vault: None,
            worker: None,
            notes: HashMap::new(),
            current: None,
            pens: HashMap::new(),
            pen: None,
            pen_case: PenCase::default(),
            are_pens_new: false,
            sorting: Sorting::default(),
            language: None,
            marks: Marks::default(),
            all_marks: AllMarks::default(),
            drawing: None,
            choice: None,
            clip: None,
            wanted_page: Cell::default(),
            pictures: RefCell::default(),
            loading: None,
            search: String::new(),
            found: Vec::new(),
            listed: Vec::new(),
            folder: Some(String::new()),
            open_folders: BTreeSet::new(),
            is_side_open: true,
            has_strip: false,
            is_full: false,
            folders: BTreeMap::new(),
            all: 0,
            previews: RefCell::default(),
            scanned: None,
            notice: None,
            new_note: None,
            extract: None,
            asked: None,
            bin: None,
            confirm_close: None,
            leaving: None,
            may_quit: false,
            cursor: None,
            claude: None,
            show_settings: false,
            devices_page: None,
            devices: None,
            connecting: None,
            import: None,
            import_picker: None,
            samsung_file: None,
            inserting: Vec::new(),
            samsung_report: None,
            picker: None,
            settings,
            screenshot: None,
            ctx,
        }
    }

    /// Starts with this in the pen case, as [`PenCase::to_string`] wrote it.
    pub fn with_pens(mut self, pens: &str) -> Self {
        self.pen_case = PenCase::read(pens);
        self
    }

    /// Remembers the pen case for the next start.
    fn remember_pens(&mut self) {
        if std::mem::take(&mut self.are_pens_new) {
            if let Some(settings) = self.settings.clone() {
                let pens = self.pen_case.to_string();
                self.send(Command::RememberPens(settings, pens));
            }
        }
    }

    /// Starts with this order, as [`Sorting::word`] wrote it.
    pub fn with_sorting(mut self, sorting: &str) -> Self {
        self.sorting = Sorting::read(sorting);
        self
    }

    /// Starts with this language chosen.
    pub fn with_language(mut self, language: Option<Language>) -> Self {
        self.language = language;
        self
    }

    /// Starts with these pins and colours, as [`AllMarks::to_string`] wrote them.
    pub fn with_marks(mut self, marks: &str) -> Self {
        self.all_marks = AllMarks::read(marks);
        self
    }

    /// Changes pins or colours of folders, and remembers them for the next start.
    fn mark(&mut self, change: impl FnOnce(&mut Marks)) {
        let old = self.marks.clone();
        change(&mut self.marks);
        if self.marks == old {
            return;
        }
        if let Some(vault) = &self.vault {
            self.all_marks.keep(vault, self.marks.clone());
        }
        self.list();
        if let Some(settings) = self.settings.clone() {
            self.send(Command::RememberMarks(settings, self.all_marks.to_string()));
        }
    }

    /// Takes one screenshot once everything is loaded, and hands it to `done`.
    pub fn with_screenshot(mut self, done: ScreenshotDone) -> Self {
        self.screenshot = Some(Screenshot { settled: 0, done });
        self
    }

    /// Opens the vault `root`. Every note must be saved already.
    pub fn open_vault(&mut self, root: PathBuf) {
        self.marks = self.all_marks.of(&root);
        self.notes.clear();
        self.current = None;
        self.pens.clear();
        self.pen = None;
        self.drawing = None;
        self.inserting.clear();
        self.import = None;
        self.loading = None;
        self.search.clear();
        self.found.clear();
        self.listed.clear();
        self.folder = Some(String::new());
        self.open_folders.clear();
        self.extract = None;
        self.asked = None;
        self.bin = None;
        self.folders.clear();
        self.all = 0;
        self.notice = None;
        self.new_note = None;
        self.confirm_close = None;
        // Remembered for the next start, which may happen in another folder.
        let root = std::path::absolute(&root).unwrap_or(root);
        self.previews = RefCell::new(Previews::new(root.clone()));
        self.vault = Some(root);
        self.start_worker();
    }

    fn start_worker(&mut self) {
        if let Some(root) = &self.vault {
            let ctx = self.ctx.clone();
            self.scanned = None;
            self.devices = None;
            self.worker = Some(Worker::start(root.clone(), move || ctx.request_repaint()));
            self.send(Command::Search(self.search.clone()));
            self.send(Command::CleanBin(pens::milliseconds()));
            if let Some(settings) = self.settings.clone() {
                // Only into the user's own folder, not into another one chosen in between.
                if self.vault == own_folder::own_folder() {
                    self.send(Command::Fetch(settings.clone()));
                }
                self.send(Command::StartDevices(settings));
            }
        }
    }

    /// The shown note.
    pub(crate) fn shown(&self) -> Option<&OpenNote> {
        self.notes.get(self.current.as_ref()?)
    }

    /// Names of the notes that keep the window from closing, if the user has to decide.
    pub(crate) fn blocking_leave(&self) -> Option<Vec<&NotePath>> {
        self.leaving.as_ref()?;
        if self.notes.values().any(|n| n.saving) || self.pens.values().any(|n| n.saving) {
            return None;
        }
        let mut unsaved: Vec<&NotePath> = self
            .notes
            .iter()
            .filter(|(_, n)| n.has_unsaved() && n.problem.is_some())
            .map(|(path, _)| path)
            .collect();
        let failed = self.pens.iter().filter(|(_, n)| n.problem.is_some());
        unsaved.extend(failed.map(|(path, _)| path));
        unsaved.sort();
        (!unsaved.is_empty()).then_some(unsaved)
    }

    /// Sends a command to the background thread.
    fn send(&mut self, command: Command) {
        let sent = self
            .worker
            .as_ref()
            .is_some_and(|w| w.tx.send(command).is_ok());
        if !sent {
            self.worker_lost();
        }
    }

    fn worker_lost(&mut self) {
        if let Some(worker) = self.worker.take() {
            // Its last words may explain it: the folder could not be opened.
            while let Ok(reply) = worker.rx.try_recv() {
                self.take(reply);
            }
            self.extract = None;
            if self.vault.is_none() {
                return;
            }
        }
        self.loading = None;
        if let Some(import) = self.import.as_mut().filter(|i| i.waiting() > 0) {
            let rest = import.waiting();
            import.queue.clear();
            import.running = false;
            let what = tr(format!("{rest} files"));
            import.failed.push((what, WORKER_LOST.to_owned()));
        }
        self.notice = Some(WORKER_LOST.to_owned());
        for note in self.notes.values_mut().filter(|n| n.saving) {
            note.saving = false;
            // A deleted file stays deleted: the text here is still the last copy.
            if note.problem.is_none() {
                note.problem = Some(Problem::Failed(WORKER_LOST.to_owned()));
            }
        }
        for note in self.pens.values_mut().filter(|n| n.saving) {
            note.saving = false;
            note.problem = Some(WORKER_LOST.to_owned());
        }
    }

    /// Does what the user asked for at the time `now` (seconds). The only place that acts on
    /// [`Action`]s.
    pub fn execute(&mut self, action: Action, now: f64) {
        match action {
            Action::PickFolder => self.pick_folder(),
            Action::Refresh => self.refresh(),
            Action::Search(text) => {
                self.search.clone_from(&text);
                self.send(Command::Search(text));
            }
            Action::ShowFolder(folder) => {
                folders::reveal(
                    &mut self.open_folders,
                    folder.as_deref().unwrap_or_default(),
                );
                self.folder = folder;
                self.bin = None;
                self.list();
            }
            Action::ToggleFolder(folder) => {
                if !self.open_folders.remove(&folder) {
                    self.open_folders.insert(folder);
                }
            }
            Action::ToggleSide => self.is_side_open = !self.is_side_open,
            Action::ToggleStrip => self.has_strip = !self.has_strip,
            Action::GoToPage(page) => {
                self.wanted_page.set(Some(page));
                self.ctx.request_repaint();
            }
            Action::FullScreen(on) => self.set_full(on),
            Action::Home => self.home(),
            Action::Open(path) => self.open(path),
            Action::Edit(text) => {
                if let Some(note) = self.shown_mut() {
                    note.doc.edit(&text, now);
                    note.last_edit = now;
                }
            }
            Action::Speak(language) => {
                self.language = language;
                lang::choose(language);
                if let Some(settings) = self.settings.clone() {
                    self.send(Command::RememberLanguage(settings, language));
                }
            }
            Action::Sort(sorting) => {
                self.sorting = sorting;
                self.list();
                if let Some(settings) = self.settings.clone() {
                    self.send(Command::RememberSorting(settings, sorting.word()));
                }
            }
            Action::Pin(note) => self.mark(|marks| marks.toggle_pin(note.as_str())),
            Action::ColorFolder(folder, color) => {
                self.mark(|marks| marks.set_color(&folder, color));
            }
            Action::PickPen(case) => self.pick_pen(case, now),
            Action::Draw(what) => self.draw(what, now),
            Action::Lasso(step) => self.lasso(step, now),
            Action::Insert(source, page, middle) => self.insert(source, page, middle),
            Action::Type(step) => self.type_text(step, now),
            Action::Page(page, step) => self.change_page(&page, step, now),
            Action::Undo if self.pen.is_some() => self.step_pen(now, false),
            Action::Redo if self.pen.is_some() => self.step_pen(now, true),
            Action::Undo => self.step(now, Document::undo),
            Action::Redo => self.step(now, Document::redo),
            Action::Save => {
                if let Some(path) = self.current.clone() {
                    self.retry(&path);
                } else if let Some(path) = self.pen.clone() {
                    self.retry_pen(&path);
                }
            }
            Action::Extract(chars) => self.extract(chars),
            Action::Tidy(step) => self.tidy(step),
            Action::NewNote(kind) if self.vault.is_some() => {
                let name = String::new();
                let error = None;
                self.new_note = Some(NewNote { kind, name, error });
            }
            Action::NewNote(_) => {}
            Action::NewNoteName(name) => {
                if let Some(new) = &mut self.new_note {
                    new.name = name;
                    new.error = None;
                }
            }
            Action::CreateNote => self.create_note(),
            Action::CancelNewNote => self.new_note = None,
            Action::SaveAsCopy => {
                if let (Some(path), Some(note)) = (self.current.clone(), self.shown()) {
                    let bytes = note.doc.to_bytes().into();
                    self.send(Command::SaveCopy(path, bytes));
                }
            }
            Action::UseDiskVersion => self.use_disk_version(),
            Action::Overwrite => {
                if let (Some(path), Some(note)) = (self.current.clone(), self.shown_mut()) {
                    if let Some(Problem::Changed(bytes)) = note.problem.take() {
                        // From now on my text is a change of the file as it is now.
                        match note.doc.set_base(bytes.clone()) {
                            Ok(()) => self.save(&path),
                            Err(e) => {
                                note.problem = Some(Problem::Changed(bytes));
                                self.notice = Some(e.to_string());
                            }
                        }
                    }
                }
            }
            Action::WriteAgain => {
                if let Some(path) = self.current.clone() {
                    self.write_again(&path);
                }
            }
            Action::CloseNote if self.shown().is_some_and(OpenNote::has_unsaved) => {
                self.confirm_close.clone_from(&self.current);
            }
            Action::CloseNote => {
                if let Some(path) = self.current.take() {
                    self.notes.remove(&path);
                }
            }
            Action::CloseAnyway => {
                if let Some(path) = self.confirm_close.take() {
                    self.notes.remove(&path);
                    self.current.take_if(|current| *current == path);
                }
            }
            Action::CloseCancel => self.confirm_close = None,
            Action::LeaveRetry => {
                let paths: Vec<NotePath> = self.notes.keys().cloned().collect();
                for path in paths {
                    self.write_again(&path);
                    self.retry(&path);
                }
                let paths: Vec<NotePath> = self.pens.keys().cloned().collect();
                for path in paths {
                    self.retry_pen(&path);
                }
            }
            Action::LeaveAnyway => self.leave(),
            Action::LeaveCancel => self.leaving = None,
            Action::ShowClaude if self.connecting.is_some() => {
                self.claude = Some(Claude::Connecting);
            }
            Action::ShowClaude => self.claude = Some(Claude::Ask),
            Action::ConnectClaude => self.connect_claude(),
            Action::CloseClaude => self.claude = None,
            Action::ShowSettings => self.show_settings = true,
            Action::CloseSettings => self.show_settings = false,
            Action::ShowDevices => self.devices_page = Some(DevicesPage::default()),
            Action::CloseDevices => {
                self.devices_page = None;
                self.send(Command::Devices(devices::Ask::EndPairing));
            }
            Action::DevicesTyped(code, address) => {
                self.devices_page = Some(DevicesPage { code, address });
            }
            Action::Devices(ask) => {
                if self.devices_page.is_some() {
                    self.devices_page = Some(DevicesPage::default());
                }
                self.send(Command::Devices(ask));
            }
            Action::Monitor(on) => {
                monitor::set(on);
                if let Some(settings) = self.settings.clone() {
                    self.send(Command::RememberMonitor(settings, on));
                }
            }
            Action::PickImport => self.pick_import(),
            Action::SaveForSamsung => self.save_for_samsung(),
            Action::CloseSamsungFile => self.samsung_report = None,
            Action::Import(files) => {
                if self.vault.is_some() && !files.is_empty() {
                    self.import.get_or_insert_default().queue.extend(files);
                    self.import_next();
                }
            }
            // While files are waiting, the report would come back anyway.
            Action::CloseImport => {
                self.import.take_if(|import| import.waiting() == 0);
            }
        }
    }

    fn shown_mut(&mut self) -> Option<&mut OpenNote> {
        self.notes.get_mut(self.current.as_ref()?)
    }

    fn step(&mut self, now: f64, step: fn(&mut Document) -> Option<usize>) {
        if let Some(note) = self.shown_mut() {
            if let Some(cursor) = step(&mut note.doc) {
                note.last_edit = now;
                self.cursor = Some(cursor);
            }
        }
    }

    fn refresh(&mut self) {
        if self.worker.is_none() {
            self.notice = None;
            self.start_worker();
        } else {
            self.send(Command::Rescan);
            self.retry_hidden_pens();
        }
        if let Some(path) = self.current.clone() {
            self.send(Command::Read(path));
        } else if let Some(path) = &self.pen {
            self.send(Command::ReadPen(path.clone()));
        }
    }

    /// Whether the tiles are what a search found.
    pub(crate) fn is_searching(&self) -> bool {
        !self.search.trim().is_empty()
    }

    /// Works out which notes are on the tiles: those right in the chosen folder, pinned ones and then
    /// the others in the chosen order, or the best
    /// matches of a search in and below it.
    fn list(&mut self) {
        let is_searching = self.is_searching();
        let here = |note: &&Listed| match self.folder.as_deref() {
            None => true,
            Some(folder) if !is_searching => note.path.folder() == folder,
            Some("") => true,
            Some(folder) => note
                .path
                .folder()
                .strip_prefix(folder)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/')),
        };
        self.listed = self.found.iter().filter(here).cloned().collect();
        if !is_searching {
            self.sorting.sort(&mut self.listed);
            let marks = &self.marks;
            self.listed
                .sort_by_key(|note| !marks.is_pinned(note.path.as_str()));
        }
    }

    fn set_full(&mut self, on: bool) {
        if self.is_full != on {
            self.is_full = on;
            let command = egui::ViewportCommand::Fullscreen(on);
            self.ctx.send_viewport_cmd(command);
        }
    }

    fn home(&mut self) {
        self.set_full(false);
        if matches!(self.shown(), Some(n) if n.problem == Some(Problem::Missing)) {
            // Without a file it has no tile, so there would be no way back to its text.
            self.confirm_close.clone_from(&self.current);
            return;
        }
        if let Some(path) = self.current.take() {
            view::unmark(&self.ctx, &path);
            self.save(&path);
        }
        self.show_pen(None);
        self.bin = None;
        self.loading = None;
        self.cursor = None;
    }

    fn open(&mut self, path: NotePath) {
        if self.vault.is_none() {
            return;
        }
        if let Some(old) = self.current.clone().filter(|old| *old != path) {
            self.save(&old);
        }
        self.notice = None;
        self.cursor = None;
        if path.kind() == NoteKind::Pen {
            if self.pens.contains_key(&path) {
                // Not saved yet, so this is newer than the file.
                self.loading = None;
                self.current = None;
                self.show_pen(Some(path.clone()));
            } else {
                self.loading = Some(path.clone());
            }
            self.send(Command::ReadPen(path));
            return;
        }
        if self.notes.contains_key(&path) {
            self.loading = None;
            self.current = Some(path.clone());
            self.show_pen(None);
        } else {
            self.loading = Some(path.clone());
        }
        // Also for a note in memory: the file may have changed meanwhile.
        self.send(Command::Read(path));
    }

    /// Saves the note if it has unsaved text and nothing is in the way.
    fn save(&mut self, path: &NotePath) {
        let Some(note) = self.notes.get_mut(path) else {
            return;
        };
        if note.saving || note.problem.is_some() || !note.doc.is_dirty() {
            return;
        }
        note.saving = true;
        let command = Command::Save {
            note: path.clone(),
            bytes: note.doc.to_bytes().into(),
            base: note.doc.base().clone(),
        };
        self.send(command);
    }

    /// Writes a note whose file was deleted.
    fn write_again(&mut self, path: &NotePath) {
        let Some(note) = self.notes.get_mut(path) else {
            return;
        };
        if note.saving || !matches!(note.problem, Some(Problem::Missing)) {
            return;
        }
        note.saving = true;
        let bytes = note.doc.to_bytes().into();
        self.send(Command::Create(path.clone(), bytes));
    }

    /// Like [`Self::save`], also after a failure. A conflict still needs a decision.
    fn retry(&mut self, path: &NotePath) {
        if let Some(note) = self.notes.get_mut(path) {
            if matches!(note.problem, Some(Problem::Failed(_))) {
                note.problem = None;
            }
        }
        self.save(path);
    }

    fn create_note(&mut self) {
        let Some(new) = &mut self.new_note else {
            return;
        };
        // The new note belongs where the user is looking.
        let name = match &self.folder {
            Some(folder) if !folder.is_empty() => format!("{folder}/{}", new.name),
            _ => new.name.clone(),
        };
        match NotePath::for_new(&name, new.kind) {
            Ok(path)
                if self.notes.get(&path).is_some_and(OpenNote::has_unsaved)
                    || self.pens.get(&path).is_some_and(OpenPen::has_unsaved) =>
            {
                // Its file was deleted, but the text is still here and must not be replaced.
                self.new_note = None;
                self.open(path);
                self.notice = Some(
                    "This note is still open with unsaved changes. Save or close it first."
                        .to_owned(),
                );
            }
            Ok(path) if path.kind() == NoteKind::Pen => {
                match Notebook::new().and_then(|n| n.to_bytes()) {
                    Ok(bytes) => self.send(Command::Create(path, bytes.into())),
                    Err(e) => new.error = Some(e.to_string()),
                }
            }
            Ok(path) => {
                let text = format!("# {}\n\n", path.title());
                self.send(Command::Create(path, text.into_bytes().into()));
            }
            Err(e) => new.error = Some(e.to_string()),
        }
    }

    fn use_disk_version(&mut self) {
        let Some(note) = self.shown_mut() else {
            return;
        };
        if let Some(Problem::Changed(bytes)) = note.problem.take() {
            if let Err(e) = note.doc.take_disk_version(bytes.clone()) {
                note.problem = Some(Problem::Changed(bytes));
                self.notice = Some(e.to_string());
            } else if let Some(path) = &self.current {
                view::unmark(&self.ctx, path);
            }
        }
    }

    fn pick_folder(&mut self) {
        if self.picker.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let ctx = self.ctx.clone();
        let start = self.vault.clone();
        std::thread::spawn(move || {
            let mut dialog =
                rfd::FileDialog::new().set_title(tr("Choose the folder with your notes"));
            if let Some(start) = start {
                dialog = dialog.set_directory(start);
            }
            let wide = |folder: &PathBuf| own_folder::is_too_wide(folder);
            let picked = dialog.pick_folder().map(|folder| match wide(&folder) {
                true => Err(own_folder::TOO_WIDE),
                false => Ok(folder),
            });
            let _ = tx.send(picked);
            ctx.request_repaint();
        });
        self.picker = Some(rx);
    }

    fn pick_import(&mut self) {
        if self.import_picker.is_some() || self.vault.is_none() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let files = rfd::FileDialog::new()
                .set_title(tr("Choose the exported notes"))
                .add_filter("Samsung Notes", &["sdocx", "sdoc"])
                .pick_files();
            let _ = tx.send(files.unwrap_or_default());
            ctx.request_repaint();
        });
        self.import_picker = Some(rx);
    }

    fn save_for_samsung(&mut self) {
        let shown = self.pen.as_ref().and_then(|p| Some((p, self.pens.get(p)?)));
        let Some((path, open)) = shown.filter(|_| self.samsung_file.is_none()) else {
            return;
        };
        let (title, note) = (path.title().to_owned(), open.note.clone());
        let (tx, rx) = mpsc::channel();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(samsung_file::ask_and_save(
                &note,
                &title,
                pens::milliseconds(),
            ));
            ctx.request_repaint();
        });
        self.samsung_file = Some(rx);
    }

    fn connect_claude(&mut self) {
        self.claude = Some(Claude::Connecting);
        if self.connecting.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let result = std::env::current_exe()
                .map_err(|e| e.to_string())
                .and_then(|exe| claude::connect(exe.parent().unwrap_or(&exe)));
            let _ = tx.send(result);
            ctx.request_repaint();
        });
        self.connecting = Some(rx);
    }

    /// Takes in everything that arrived from other threads.
    fn drain(&mut self) {
        if let Some(picker) = &self.picker {
            match picker.try_recv() {
                Err(TryRecvError::Empty) => {}
                answer => {
                    self.picker = None;
                    match answer {
                        Ok(Some(Ok(folder))) => self.leaving = Some(Leaving::ToVault(folder)),
                        Ok(Some(Err(reason))) => self.notice = Some(reason.to_owned()),
                        _ => {}
                    }
                }
            }
        }
        if let Some(picker) = &self.import_picker {
            match picker.try_recv() {
                Err(TryRecvError::Empty) => {}
                answer => {
                    self.import_picker = None;
                    let files = answer.unwrap_or_default();
                    self.execute(Action::Import(files), 0.0);
                }
            }
        }
        if let Some(saving) = &self.samsung_file {
            match saving.try_recv() {
                Err(TryRecvError::Empty) => {}
                answer => {
                    self.samsung_file = None;
                    let lost = "The Samsung Notes file was not saved. Please try again.";
                    self.samsung_report = answer.unwrap_or_else(|_| Some(lost.to_owned()));
                }
            }
        }
        if let Some(connecting) = &self.connecting {
            match connecting.try_recv() {
                Err(TryRecvError::Empty) => {}
                answer => {
                    self.connecting = None;
                    let lost = Err("Connecting stopped. Please try again.".to_owned());
                    self.claude = Some(Claude::Done(answer.unwrap_or(lost)));
                }
            }
        }
        while let Some(worker) = &self.worker {
            match worker.rx.try_recv() {
                Ok(reply) => self.take(reply),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => self.worker_lost(),
            }
        }
    }

    /// Takes in one answer of the background thread.
    fn take(&mut self, reply: Reply) {
        match reply {
            Reply::NoVault(e) => {
                self.vault = None;
                self.worker = None;
                self.loading = None;
                self.notice = Some(e.to_string());
            }
            Reply::Found {
                search,
                notes,
                folders,
                all,
            } => {
                self.all = all;
                self.folders = folders;
                // A folder that is gone cannot be chosen any more.
                let is_gone = |f: &String| !f.is_empty() && !self.folders.contains_key(f);
                if self.folder.as_ref().is_some_and(is_gone) {
                    self.folder = Some(String::new());
                }
                if search == self.search {
                    self.found = notes;
                }
                self.list();
            }
            Reply::Tidied(tidy, result) => self.take_tidied(tidy, result),
            Reply::Bin(notes) => self.take_bin(notes),
            Reply::Devices(state) => self.take_devices(state),
            Reply::Remembered(Ok(())) => {}
            Reply::Remembered(Err(e)) => {
                self.notice = Some(format!("Knowlify cannot remember this setting: {e}"));
            }
            Reply::NotRemembered(e) => {
                self.notice = Some(format!(
                    "Knowlify cannot remember this folder for the next start: {e}"
                ));
            }
            Reply::Scanned(unreadable) => {
                if self.scanned.is_none() {
                    self.remember_vault();
                }
                self.scanned = Some(unreadable);
            }
            Reply::Read(path, Ok(bytes)) => self.take_read(path, bytes),
            Reply::Read(path, Err(e)) => {
                match self.notes.get_mut(&path) {
                    Some(note) if matches!(e, ReadError::Missing) => {
                        if !note.saving {
                            note.problem = Some(Problem::Missing);
                        }
                    }
                    _ => self.notice = Some(format!("{path}: {e}")),
                }
                if self.loading.as_ref() == Some(&path) {
                    self.loading = None;
                }
            }
            Reply::ReadPen(path, result) => self.take_pen(path, result),
            Reply::SavedPen(path, edits, result) => self.take_saved_pen(path, edits, result),
            Reply::Fetched(from, result, synced) => {
                let from = from.display();
                self.notice = Some(match result {
                    Ok((copied, failed)) => {
                        let rest = match failed {
                            0 => String::new(),
                            n => format!(" {n} files or folders there could not be read."),
                        };
                        let sync = if synced {
                            " The exchange with your other devices is paused: they still have the files of the old \
                             folder."
                        } else {
                            ""
                        };
                        format!(
                            "Knowlify now has a folder of its own for your notes. {copied} were copied from {from}, \
                             where nothing was changed.{rest}{sync}"
                        )
                    }
                    Err(reason) => format!("Your notes could not be copied from {from}: {reason}"),
                });
                self.send(Command::Rescan);
            }
            Reply::Imported(file, result) => {
                let import = self.import.get_or_insert_default();
                import.running = false;
                match result {
                    Ok(new) => import.done.push(new),
                    Err(reason) => import.failed.push((file, reason)),
                }
                self.import_next();
            }
            Reply::Saved(path, result) => self.take_saved(&path, result),
            Reply::Created(path, result) if self.is_extract(&path) => {
                if result.is_ok() {
                    self.mark(|marks| marks.created(path.as_str()));
                }
                self.take_extracted(result);
            }
            Reply::Created(path, result) => {
                // `saving`: the note was written again. Otherwise it is a new one.
                if self.notes.get(&path).is_some_and(|n| n.saving) {
                    self.take_saved(&path, result);
                } else {
                    if result.is_ok() {
                        self.mark(|marks| marks.created(path.as_str()));
                    }
                    self.take_created(path, result);
                }
            }
            Reply::Copied(path, bytes, result) => self.take_copied(&path, &bytes, result),
        }
    }

    fn remember_vault(&mut self) {
        if let Some(settings) = self.settings.clone() {
            self.send(Command::Remember(settings));
        }
    }

    fn take_devices(&mut self, state: devices::State) {
        let changes = |state: &devices::State| match state {
            devices::State::On(status) => status.changes,
            _ => 0,
        };
        let before = self.devices.as_ref().map_or(0, changes);
        let has_new_notes = changes(&state) > before;
        self.devices = Some(state);
        if has_new_notes {
            self.refresh();
        }
    }

    fn take_read(&mut self, path: NotePath, bytes: Arc<[u8]>) {
        if let Some(note) = self.notes.get_mut(&path) {
            if note.saving {
                return; // the save compares with the file itself
            }
            if *note.doc.base() == bytes {
                if matches!(note.problem, Some(Problem::Missing | Problem::Changed(_))) {
                    note.problem = None;
                }
            } else if note.doc.is_dirty() {
                note.problem = Some(Problem::Changed(bytes));
            } else if let Err(e) = note.doc.take_disk_version(bytes) {
                self.notes.remove(&path);
                self.current.take_if(|current| *current == path);
                self.notice = Some(format!("{path}: {e}"));
            } else {
                note.problem = None;
                view::unmark(&self.ctx, &path);
            }
            return;
        }
        if self.loading.as_ref() != Some(&path) {
            return; // the user went on to another note
        }
        self.loading = None;
        match Document::from_bytes(bytes) {
            Ok(doc) => {
                self.notes.insert(path.clone(), OpenNote::new(doc));
                self.current = Some(path);
                self.show_pen(None);
            }
            Err(e) => self.notice = Some(format!("{path}: {e}")),
        }
    }

    fn take_saved(&mut self, path: &NotePath, result: Result<Arc<[u8]>, SaveError>) {
        let Some(note) = self.notes.get_mut(path) else {
            return;
        };
        note.saving = false;
        note.problem = match result {
            Ok(bytes) => match note.doc.set_base(bytes) {
                Ok(()) => None,
                Err(e) => Some(Problem::Failed(e.to_string())),
            },
            Err(SaveError::ChangedOnDisk(bytes)) => Some(Problem::Changed(bytes)),
            Err(SaveError::Missing) => Some(Problem::Missing),
            Err(e @ SaveError::Exists) => {
                // The deleted file is back: look at it, which may lead to a conflict.
                self.notice = Some(e.to_string());
                self.send(Command::Read(path.clone()));
                return;
            }
            Err(e) if matches!(note.problem, Some(Problem::Missing)) => {
                // Writing a deleted note again failed: the text here is still the last copy.
                self.notice = Some(format!("{path}: {e}"));
                return;
            }
            Err(e) => Some(Problem::Failed(e.to_string())),
        };
    }

    fn take_created(&mut self, path: NotePath, result: Result<Arc<[u8]>, SaveError>) {
        match result {
            Ok(_) if path.kind() == NoteKind::Pen => {
                self.new_note = None;
                self.open(path);
            }
            Ok(bytes) => {
                self.new_note = None;
                if let Some(old) = self.current.clone() {
                    self.save(&old);
                }
                let shown = match self.notes.get_mut(&path) {
                    // Its file had been deleted. Unsaved text goes into the new file; saved text
                    // comes back with undo.
                    Some(note) if note.has_unsaved() => {
                        note.problem = None;
                        note.doc.set_base(bytes)
                    }
                    Some(note) => note.doc.take_disk_version(bytes),
                    None => Document::from_bytes(bytes).map(|doc| {
                        self.notes.insert(path.clone(), OpenNote::new(doc));
                    }),
                };
                if let Err(e) = shown {
                    self.notice = Some(format!("{path}: {e}"));
                    return;
                }
                self.loading = None;
                self.show_pen(None);
                self.current = Some(path);
                self.cursor = self.shown().map(|n| n.doc.text().chars().count());
            }
            Err(e) => match &mut self.new_note {
                Some(new) => new.error = Some(e.to_string()),
                None => self.notice = Some(format!("{path}: {e}")),
            },
        }
    }

    fn take_copied(
        &mut self,
        path: &NotePath,
        bytes: &Arc<[u8]>,
        result: Result<NotePath, SaveError>,
    ) {
        let copy = match result {
            Ok(copy) => copy,
            Err(e) => {
                self.notice = Some(format!("The copy could not be saved. {e}"));
                return;
            }
        };
        self.notice = Some(format!("Your text was saved as {copy}"));
        let Some(note) = self.notes.get_mut(path) else {
            return;
        };
        if note.saving || note.doc.to_bytes() != **bytes {
            return; // saved after all, or more was typed that is not in the copy
        }
        let on_disk = match note.problem.take() {
            Some(Problem::Changed(now)) => now,
            _ => note.doc.base().clone(),
        };
        if let Err(e) = note.doc.take_disk_version(on_disk) {
            self.notes.remove(path);
            self.current.take_if(|current| current == path);
            self.notice = Some(format!("Your text was saved as {copy}. {path}: {e}"));
        }
    }

    /// Saves notes whose time has come. Returns the seconds until the next one, if any.
    fn autosave(&mut self, now: f64) -> Option<f64> {
        let mut due = Vec::new();
        let mut next: Option<f64> = None;
        for (path, note) in &self.notes {
            if !note.doc.is_dirty() || note.saving || note.problem.is_some() {
                continue;
            }
            let wait = note.last_edit + AUTOSAVE_AFTER - now;
            if wait <= 0.0 || self.leaving.is_some() || self.current.as_ref() != Some(path) {
                due.push(path.clone());
            } else {
                next = Some(next.map_or(wait, |n| n.min(wait)));
            }
        }
        for path in due {
            self.save(&path);
        }
        let mut due = Vec::new();
        for (path, note) in &self.pens {
            let Some(wait) = note.wait(now) else {
                continue;
            };
            if wait <= 0.0 || self.leaving.is_some() || self.pen.as_ref() != Some(path) {
                due.push(path.clone());
            } else {
                next = Some(next.map_or(wait, |n| n.min(wait)));
            }
        }
        for path in due {
            self.save_pen(&path);
        }
        next
    }

    /// Hands the next file to the worker, unless it is still busy with one.
    fn import_next(&mut self) {
        let Some(import) = self.import.as_mut().filter(|i| !i.running) else {
            return;
        };
        if let Some(file) = import.queue.pop_front() {
            import.running = true;
            self.send(Command::Import(file));
        }
    }

    /// Goes on with closing or changing the vault once every note is saved.
    fn try_leave(&mut self) {
        if self.import.as_ref().is_some_and(|i| i.waiting() > 0) {
            // The rest would be missing without a word. The dialog shows how far it is.
            self.leaving = None;
            return;
        }
        if self.leaving.is_some() && self.holds_inserts() {
            self.leaving = None;
            let notice =
                "Something is still being inserted. Wait for it, or close again to go without it.";
            self.notice = Some(notice.to_owned());
            return;
        }
        let has_unsaved = self.notes.values().any(OpenNote::has_unsaved)
            || self.pens.values().any(OpenPen::has_unsaved);
        if self.leaving.is_some() && !has_unsaved {
            self.leave();
        }
    }

    fn leave(&mut self) {
        match self.leaving.take() {
            Some(Leaving::Quit) => {
                self.may_quit = true;
                self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Some(Leaving::ToVault(root)) => self.open_vault(root),
            None => {}
        }
    }

    /// Draws one frame and does what the user asked for in it.
    pub fn frame(&mut self, ui: &mut egui::Ui) {
        monitor::thread("Window");
        // The time between two frames is mostly waiting for the user, so the work has its own bar.
        frame_mark!();
        zone!("Frame");
        let ctx = ui.ctx().clone();
        self.drain();
        let (now, focused, close) = ctx.input(|i| {
            (
                i.time,
                i.events.contains(&egui::Event::WindowFocused(true)),
                i.viewport().close_requested(),
            )
        });
        if focused && self.worker.is_some() {
            self.refresh();
        }
        if close && !self.may_quit {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.leaving = Some(Leaving::Quit);
        }
        self.take_inserts(now);
        if large::refuse_paste(&ctx) {
            self.notice = Some(large::TOO_MUCH.to_owned());
        }
        let actions = view::draw(ui, self);
        self.cursor = None;
        if !actions.is_empty() {
            ctx.request_repaint(); // to show what they did
        }
        for action in actions {
            self.execute(action, now);
        }
        if !ctx.input(|i| i.pointer.any_down()) {
            // Not for every step of a slider that is still being moved.
            self.remember_pens();
        }
        if let Some(wait) = self.hold_pen(now) {
            ctx.request_repaint_after(Duration::from_secs_f64(wait));
        }
        if let Some(wait) = self.autosave(now) {
            ctx.request_repaint_after(Duration::from_secs_f64(wait));
        }
        self.try_leave();
        self.maybe_screenshot(&ctx);
    }

    fn maybe_screenshot(&mut self, ctx: &egui::Context) {
        let pictures = self.pictures.borrow().waiting() == 0 && self.previews.borrow().is_idle();
        let loaded = self.scanned.is_some() && self.loading.is_none() && pictures;
        let loaded = loaded || self.vault.is_none();
        let Some(shot) = &mut self.screenshot else {
            return;
        };
        shot.settled = if loaded { shot.settled + 1 } else { 0 };
        // A few frames later, so the layout has settled.
        if shot.settled > 3 {
            if let Some(shot) = self.screenshot.take() {
                ctx.request_screenshot(shot.done);
            }
        }
        ctx.request_repaint();
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.frame(ui);
    }
}

#[cfg(test)]
mod attacks;
#[cfg(test)]
mod tests;
