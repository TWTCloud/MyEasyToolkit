//! State of the interface and everything that can change it, without drawing or waiting.
use crate::{
    code::{page, Code, Line, Reader},
    console::Outcome,
    description,
    input::Input,
    journal::{self, Journal, ResultStatus},
    location::{is_within, location_label, short_label, source_for, Source},
    mouse::Zones,
    repository::{
        github_contents, github_root, github_url, normalize_url, Entry, FetchError, Repository,
        Tree,
    },
    run_options::{OptionsEditor, RunOptions},
    saved_sources::SavedSources,
    script::{can_use_sudo, is_script, shell, Interpreters, Shell},
    texts::{t, Problem},
    theme::Theme,
};
use semver::Version;
use std::{
    collections::{HashMap, HashSet},
    sync::{mpsc, Arc},
    thread,
    time::{Duration, Instant},
};
use url::Url;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    List,
    Actions,
    Sources,
    Path,
    Search,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    Parent,
    /// Index into `App::entries`.
    Entry(usize),
    /// Offers to search beyond the folder.
    SearchFurther,
}

/// How far a search goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Folder,
    Subfolders,
    Repository,
}

/// While a search goes beyond the folder, `App::entries` holds everything found there.
pub struct Wide {
    /// Path of each entry.
    pub paths: Vec<String>,
    pub complete: bool,
    /// What the folder itself contains, for when the search ends.
    folder: Vec<Entry>,
    /// Descriptions are only fetched for what the user looks at: there may be thousands.
    sidecars: HashMap<Url, Url>,
}

/// Work that needs the contents of a location, possibly after a network request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Open(Url),
    OpenRoot(Url),
    OpenGithub(Url),
    SearchFurther(Url),
    ResolveScript(Entry),
    Read(Entry),
    RunSeriesStep(Entry),
}

impl Action {
    pub fn url(&self) -> &Url {
        match self {
            Self::Open(url)
            | Self::OpenRoot(url)
            | Self::OpenGithub(url)
            | Self::SearchFurther(url) => url,
            Self::ResolveScript(entry) | Self::Read(entry) | Self::RunSeriesStep(entry) => {
                &entry.url
            }
        }
    }
    fn opens_folder(&self) -> bool {
        matches!(
            self,
            Self::Open(_) | Self::OpenRoot(_) | Self::OpenGithub(_)
        )
    }
}

pub enum Fetched {
    Folder(Url, Vec<Entry>),
    Tree(Tree),
    Script(Entry),
    File(Arc<Code>),
}

pub struct Loading {
    pub action: Action,
    pub started: Instant,
    receiver: mpsc::Receiver<Result<Fetched, FetchError>>,
}

/// One line of text with its two buttons.
#[derive(Default)]
pub struct Form {
    pub input: Input,
    pub problem: Option<Problem>,
}

pub enum Contents {
    Loading,
    Ready(Arc<Code>),
    Failed(Problem),
}

/// A script opened for reading: the only place from which a single script can be run.
pub struct Sheet {
    pub entry: Entry,
    pub contents: Contents,
    pub reader: Reader,
    pub options: RunOptions,
    pub sudo_available: bool,
    pub elevate: bool,
    /// Opened from the series: it is read there, and run with the others.
    pub in_series: bool,
    /// Whether the description was already part of the page.
    pub described: bool,
}

pub struct Report {
    pub steps: Vec<Step>,
    pub cursor: usize,
}

pub enum Dialog {
    SavedSources {
        cursor: usize,
    },
    Address {
        source: Source,
        form: Form,
    },
    Username {
        action: Action,
        form: Form,
    },
    Password {
        action: Action,
        username: String,
        form: Form,
    },
    Script(Sheet),
    Options(OptionsEditor),
    Series {
        cursor: usize,
        options: HashMap<Url, RunOptions>,
    },
    Report(Report),
    Journal(Reader),
    Output {
        name: String,
        text: String,
        reader: Reader,
    },
    Problem {
        problem: Problem,
        retry: Option<Action>,
    },
    Help(Reader),
    Quit,
}

/// A dialog and its focused button; `None` leaves the focus on its field, text or list.
pub struct Overlay {
    pub dialog: Dialog,
    pub button: Option<usize>,
    /// Since when the question to run is on screen, or was last answered too early.
    pub asked: Option<Instant>,
}

/// Longer than a double click, and than the time before a key held down repeats itself.
const ANSWER_DELAY: Duration = Duration::from_millis(800);

impl Overlay {
    /// The gesture that opens a question must not answer it as well.
    pub fn answerable(&self) -> bool {
        self.asked
            .is_some_and(|asked| asked.elapsed() >= ANSWER_DELAY)
    }
}

pub enum StepResult {
    Finished,
    Failed(u32),
    NotStarted(Problem),
    NotRun,
}

pub struct Step {
    pub entry: Entry,
    pub result: StepResult,
    pub duration: Duration,
    pub output: String,
}

pub struct Series {
    pub entries: Vec<Entry>,
    pub steps: Vec<Step>,
    pub stop_on_error: bool,
    options: HashMap<Url, RunOptions>,
}

pub enum SeriesEdit {
    MoveUp,
    MoveDown,
    Remove,
}

/// A confirmed script, ready for the console.
pub struct Run {
    pub entry: Entry,
    pub code: Arc<Code>,
    pub series: Option<(usize, usize)>,
    pub options: RunOptions,
    pub elevate: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Neutral,
    Success,
    Failure,
}

pub struct Notice {
    pub tone: Tone,
    pub text: String,
}

/// What the compatibility filter leaves out of the current folder.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hidden {
    pub bash: usize,
    pub powershell: usize,
    pub others: usize,
}

/// Contents shown beside the list for the highlighted file.
pub struct Preview {
    pub url: Url,
    pub contents: Option<Result<Arc<Code>, Problem>>,
    pub reader: Reader,
    described: bool,
}

pub struct App {
    pub repo: Repository,
    pub interpreters: Interpreters,
    pub theme: Theme,

    pub root: Option<Url>,
    /// Folder where the source was opened: Escape never climbs above it.
    opened: Option<Url>,
    pub current: Option<Url>,
    pub entries: Vec<Entry>,
    /// Description file of each script of the current folder.
    sidecars: HashMap<Url, Url>,
    pub rows: Vec<Row>,
    pub cursor: usize,
    pub offset: usize,
    /// Visible rows of the list, known once it is drawn.
    pub page: usize,
    pub show_all: bool,
    pub hidden: Hidden,
    pub query: Input,
    pub wide: Option<Wide>,
    pub preview: Option<Preview>,

    pub listings: HashMap<Url, Vec<Entry>>,
    pub trees: HashMap<Url, Tree>,
    codes: HashMap<Url, Arc<Code>>,
    /// Each script as it was last shown for reading: a series runs nothing else.
    last_read: HashMap<Url, Arc<Code>>,
    last_addresses: HashMap<Source, String>,
    pub saved_sources: SavedSources,
    descriptions: HashMap<Url, Result<String, String>>,
    loader: description::Loader,
    description_generation: u64,

    pub focus: Focus,
    /// Item reached with the arrows inside the sources, the path or the actions.
    pub focus_index: usize,
    pub overlays: Vec<Overlay>,
    pub loading: Option<Loading>,
    pub notice: Option<Notice>,
    pub releases: Option<mpsc::Receiver<Version>>,
    /// A published version newer than this one.
    pub newer: Option<Version>,

    pub selection: Vec<Entry>,
    cleared: Vec<Entry>,
    pub stop_on_error: bool,
    pub series: Option<Series>,
    run: Option<Run>,
    pub journal: Option<Journal>,
    journal_write_failed: bool,

    pub zones: Zones,
    pub hover: Option<(u16, u16)>,
    pub dragging: bool,
    pub needs_clear: bool,
    pub quit: bool,
}

impl App {
    pub fn new() -> Result<Self, reqwest::Error> {
        Ok(Self {
            repo: Repository::new()?,
            interpreters: Interpreters::detect(),
            theme: Theme::from_env(),
            root: None,
            opened: None,
            current: None,
            entries: Vec::new(),
            sidecars: HashMap::new(),
            rows: Vec::new(),
            cursor: 0,
            offset: 0,
            page: 1,
            show_all: false,
            hidden: Hidden::default(),
            query: Input::default(),
            wide: None,
            preview: None,
            listings: HashMap::new(),
            trees: HashMap::new(),
            codes: HashMap::new(),
            last_read: HashMap::new(),
            last_addresses: HashMap::new(),
            saved_sources: SavedSources::default(),
            descriptions: HashMap::new(),
            loader: description::Loader::new(),
            description_generation: 0,
            focus: Focus::List,
            focus_index: 0,
            overlays: Vec::new(),
            loading: None,
            notice: None,
            releases: None,
            newer: None,
            selection: Vec::new(),
            cleared: Vec::new(),
            stop_on_error: true,
            series: None,
            run: None,
            journal: None,
            journal_write_failed: false,
            zones: Zones::default(),
            hover: None,
            dragging: false,
            needs_clear: false,
            quit: false,
        })
    }

    // ---- Requests -------------------------------------------------------------------------

    pub fn request(&mut self, action: Action) {
        let url = action.url().clone();
        if action.opens_folder() {
            if let Some(entries) = self
                .listings
                .get(&url)
                .filter(|_| !matches!(action, Action::OpenGithub(_)))
            {
                let entries = entries.clone();
                return self.finish(action, Ok(Fetched::Folder(url, entries)));
            }
        } else if let Action::SearchFurther(_) = action {
            if let Some(tree) = self.trees.get(&url) {
                let tree = tree.clone();
                return self.finish(action, Ok(Fetched::Tree(tree)));
            }
        } else if let Some(code) = self.codes.get(&url) {
            let code = code.clone();
            return self.finish(action, Ok(Fetched::File(code)));
        }
        // A single folder or file is read at once; thousands of folders are not.
        if url.scheme() == "file" && !matches!(action, Action::SearchFurther(_)) {
            let result = fetch(&self.repo, &action);
            return self.finish(action, result);
        }
        let (sender, receiver) = mpsc::channel();
        let repo = self.repo.clone();
        self.loading = Some(Loading {
            action: action.clone(),
            started: Instant::now(),
            receiver,
        });
        // Once canceled, a request ends on its own timeout and a search in subfolders at its
        // limit; nobody listens to their result.
        thread::spawn(move || {
            let _ = sender.send(fetch(&repo, &action));
        });
    }

    /// Collect what background work has finished. Called before every frame.
    pub fn poll(&mut self) {
        while let Ok((generation, url, result)) = self.loader.results.try_recv() {
            if generation == self.description_generation {
                self.descriptions.insert(url, result);
            }
        }
        if let Some(version) = self.releases.as_ref().and_then(|r| r.try_recv().ok()) {
            self.newer = Some(version);
        }
        if let Some(loading) = &self.loading {
            if let Ok(result) = loading.receiver.try_recv() {
                let action = self.loading.take().expect("loading is set").action;
                self.finish(action, result);
            }
        }
    }

    fn finish(&mut self, action: Action, result: Result<Fetched, FetchError>) {
        match result {
            Ok(Fetched::Folder(url, entries)) => {
                let is_root = matches!(action, Action::OpenRoot(_) | Action::OpenGithub(_));
                if matches!(action, Action::OpenGithub(_)) {
                    if let Some(root) = github_root(&url) {
                        self.trees.remove(&root);
                    }
                }
                self.show_folder(url, entries, is_root);
            }
            Ok(Fetched::Tree(tree)) => self.widen_search(action.url(), tree),
            Ok(Fetched::Script(entry)) => self.read(entry, false),
            Ok(Fetched::File(code)) => match action {
                Action::RunSeriesStep(entry) => self.start_series_step(entry, code),
                _ => {
                    if action.url().scheme() != "file" {
                        self.codes.insert(action.url().clone(), code.clone());
                    }
                    self.show_code(action.url(), Contents::Ready(code));
                }
            },
            Err(FetchError::Unauthorized) => {
                let refused = self.repo.has_credentials(action.url());
                self.push(Dialog::Username {
                    action,
                    form: Form {
                        problem: refused.then(|| t().credentials_refused.problem()),
                        ..Form::default()
                    },
                });
            }
            Err(FetchError::Failed(problem)) => match action {
                Action::RunSeriesStep(entry) => self.end_series_step(
                    entry,
                    StepResult::NotStarted(problem),
                    Duration::ZERO,
                    String::new(),
                ),
                Action::Read(entry) => self.show_code(&entry.url, Contents::Failed(problem)),
                action => {
                    if let Some(form) = self.address_form() {
                        form.problem = Some(problem);
                    } else {
                        self.push(Dialog::Problem {
                            problem,
                            retry: Some(action),
                        });
                    }
                }
            },
        }
    }

    pub fn cancel_loading(&mut self) {
        let Some(loading) = self.loading.take() else {
            return;
        };
        if matches!(loading.action, Action::RunSeriesStep(_)) {
            self.end_series();
        } else {
            self.say(Tone::Neutral, t().canceled);
        }
    }

    // ---- Folders --------------------------------------------------------------------------

    fn show_folder(&mut self, url: Url, entries: Vec<Entry>, is_root: bool) {
        if url.scheme() != "file" {
            self.listings.insert(url.clone(), entries.clone());
        }
        let source = source_for(&url);
        let saved = if is_root {
            self.opened = Some(url.clone());
            self.root = Some(
                local_root(&url)
                    .or_else(|| github_root(&url))
                    .unwrap_or_else(|| url.clone()),
            );
            if source != Source::Local {
                let address = location_label(&url);
                self.last_addresses.insert(source, address);
            }
            self.saved_sources.visit(&url)
        } else {
            Ok(())
        };
        let previous = self.current.replace(url.clone());
        let highlighted = self.highlighted().map(|entry| entry.url.clone());
        self.wide = None;
        self.sidecars = description::sidecars(&entries);
        self.entries = entries;
        self.overlays
            .retain(|overlay| !matches!(overlay.dialog, Dialog::Address { .. }));
        self.query.clear();
        self.focus(Focus::List);
        self.notice = None;
        if saved.is_err() {
            self.say(Tone::Failure, t().saved_sources_write_failed);
        }
        self.offset = 0;
        self.cursor = 0;
        // Refreshing keeps the place; going up highlights the folder just left.
        let target = if previous == Some(url) {
            highlighted
        } else {
            previous
        };
        self.update_rows(target.as_ref());
        self.load_descriptions();
    }

    pub fn at_root(&self) -> bool {
        self.current == self.root
    }

    /// Rebuild the visible rows, keeping `target` highlighted when it is still there.
    fn update_rows(&mut self, target: Option<&Url>) {
        let terms: Vec<String> = self
            .query
            .text
            .to_lowercase()
            .split_whitespace()
            .map(str::to_owned)
            .collect();
        let further = if terms.is_empty() {
            None
        } else {
            self.further()
        };
        let mut hidden = Hidden::default();
        let mut rows = Vec::new();
        if terms.is_empty() && !self.at_root() {
            rows.push(Row::Parent);
        }
        let beyond = self.wide.iter().flat_map(|wide| wide.sidecars.values());
        let described: HashSet<&Url> = self.sidecars.values().chain(beyond).collect();
        let mut matching = Vec::new();
        for (index, entry) in self.entries.iter().enumerate() {
            let label = self.label(index);
            if description::protected(entry)
                || !self.show_all && self.hides(entry, label, &described, &mut hidden)
            {
                continue;
            }
            let mut label = label.trim_end_matches('/').to_lowercase();
            let name = self.name_start(&label);
            // As written on screen.
            if entry.directory {
                label.push('/');
            }
            // A folder that matches must not bring everything it holds.
            let named = |term: &String| {
                label
                    .rfind(term.as_str())
                    .is_some_and(|start| start + term.len() > name)
            };
            if terms.iter().all(|term| label.contains(term.as_str()))
                && (terms.is_empty() || terms.iter().any(named))
            {
                let starts = terms
                    .first()
                    .is_some_and(|term| label[name..].starts_with(term));
                matching.push((!starts, index));
            }
        }
        if !terms.is_empty() {
            matching.sort_by_key(|(rank, _)| *rank);
        }
        rows.extend(matching.into_iter().map(|(_, index)| Row::Entry(index)));
        rows.extend(further.map(|_| Row::SearchFurther));
        self.rows = rows;
        self.hidden = hidden;
        let first = usize::from(self.rows.first() == Some(&Row::Parent) && self.rows.len() > 1);
        self.cursor = target
            .and_then(|url| {
                self.rows
                    .iter()
                    .position(|row| matches!(row, Row::Entry(i) if self.entries[*i].url == *url))
            })
            .unwrap_or(first);
    }

    /// Whether the compatibility filter hides an entry, counting it when it does.
    fn hides(
        &self,
        entry: &Entry,
        label: &str,
        described: &HashSet<&Url>,
        hidden: &mut Hidden,
    ) -> bool {
        let dotted = label.starts_with('.')
            || self.wide.is_some() && label.contains("/.")
            || description::leaf(entry).starts_with('.');
        if !dotted && (entry.directory || self.interpreters.supports(entry)) {
            return false;
        }
        match shell(entry) {
            Some(Shell::Bash) if !dotted => hidden.bash += 1,
            Some(Shell::PowerShell) if !dotted => hidden.powershell += 1,
            // A description is already shown with its script.
            _ if described.contains(&entry.url) => {}
            _ => hidden.others += 1,
        }
        true
    }

    pub fn highlighted(&self) -> Option<&Entry> {
        match self.rows.get(self.cursor)? {
            Row::Parent | Row::SearchFurther => None,
            Row::Entry(index) => self.entries.get(*index),
        }
    }

    /// What the list calls an entry: its name, or its path in a wider search.
    pub fn label(&self, index: usize) -> &str {
        match &self.wide {
            Some(wide) => &wide.paths[index],
            None => &self.entries[index].name,
        }
    }

    /// Where the name starts in what the list calls an entry. The titles of a file index are
    /// free text: a slash in them separates nothing.
    pub fn name_start(&self, label: &str) -> usize {
        match &self.wide {
            Some(_) => label
                .trim_end_matches('/')
                .rfind('/')
                .map_or(0, |slash| slash + 1),
            None => 0,
        }
    }

    pub fn toggle_filter(&mut self) {
        self.show_all = !self.show_all;
        self.keep_place();
        self.load_missing_descriptions();
    }

    fn keep_place(&mut self) {
        let target = self.highlighted().map(|entry| entry.url.clone());
        self.update_rows(target.as_ref());
    }

    pub fn search_changed(&mut self) {
        let finished = self.query.text.trim().is_empty();
        if finished {
            self.narrow_search();
        }
        self.offset = 0;
        self.update_rows(None);
        if finished {
            self.load_missing_descriptions();
        }
    }

    pub fn clear_search(&mut self) {
        let target = self.highlighted().map(|entry| entry.url.clone());
        self.query.clear();
        self.narrow_search();
        self.update_rows(target.as_ref());
        self.load_missing_descriptions();
        self.focus(Focus::List);
    }

    /// Where a search can go on once the folder is not enough. A file index gives one folder
    /// per request: searching it all would flood its server.
    pub fn further(&self) -> Option<Scope> {
        match self.active_source() {
            _ if self.wide.is_some() => None,
            Source::Local => Some(Scope::Subfolders),
            Source::Github => Some(Scope::Repository),
            Source::Http => None,
        }
    }

    pub fn scope(&self) -> Scope {
        match self.active_source() {
            Source::Github if self.wide.is_some() => Scope::Repository,
            _ if self.wide.is_some() => Scope::Subfolders,
            _ => Scope::Folder,
        }
    }

    fn search_further(&mut self) {
        let from = match self.further() {
            Some(Scope::Repository) => self.root.clone(),
            Some(_) => self.current.clone(),
            None => None,
        };
        if let Some(url) = from {
            self.request(Action::SearchFurther(url));
        }
    }

    fn widen_search(&mut self, url: &Url, tree: Tree) {
        if url.scheme() != "file" {
            self.trees.insert(url.clone(), tree.clone());
        }
        let sidecars = description::sidecars(&tree.entries);
        let folder = std::mem::replace(&mut self.entries, tree.entries);
        self.wide = Some(Wide {
            paths: tree.paths,
            complete: tree.complete,
            folder,
            sidecars,
        });
        self.search_changed();
    }

    fn narrow_search(&mut self) {
        if let Some(wide) = self.wide.take() {
            self.entries = wide.folder;
        }
    }

    pub fn move_cursor(&mut self, delta: isize) {
        self.cursor = self
            .cursor
            .saturating_add_signed(delta)
            .min(self.rows.len().saturating_sub(1));
    }

    /// Scroll the list like a page; the highlight stays inside what is visible.
    pub fn scroll_list(&mut self, delta: isize) {
        let last = self.rows.len().saturating_sub(self.page);
        self.offset = self.offset.saturating_add_signed(delta).min(last);
        self.cursor = self
            .cursor
            .clamp(self.offset, self.offset + self.page.saturating_sub(1))
            .min(self.rows.len().saturating_sub(1));
    }

    pub fn open_highlighted(&mut self) {
        match self.rows.get(self.cursor) {
            Some(Row::Parent) => return self.parent(),
            Some(Row::SearchFurther) => return self.search_further(),
            _ => {}
        }
        let Some(entry) = self.highlighted().cloned() else {
            return;
        };
        if entry.directory {
            self.request(Action::Open(entry.url));
        } else {
            self.read(entry, false);
        }
    }

    pub fn parent(&mut self) {
        let (Some(current), Some(root)) = (&self.current, &self.root) else {
            return;
        };
        if current == root {
            return;
        }
        if let Ok(mut url) = current.join("../") {
            url.set_query(current.query());
            if is_within(&url, root) {
                self.request(Action::Open(url));
            }
        }
    }

    /// Escape in the list: undo the search, then climb back to where the source was opened.
    pub fn back(&mut self) {
        if !self.query.text.is_empty() {
            return self.clear_search();
        }
        let below = match (&self.current, &self.opened) {
            (Some(current), Some(opened)) => current != opened && is_within(current, opened),
            _ => false,
        };
        if below {
            self.parent();
        } else {
            let key = (t().key)(crossterm::event::KeyCode::Char('q'));
            self.say(Tone::Neutral, (t().escape_does_not_quit)(&key));
        }
    }

    pub fn refresh(&mut self) {
        if let Some(url) = self.current.clone() {
            self.listings.remove(&url);
            self.trees.clear();
            self.codes.clear();
            self.preview = None;
            self.request(Action::Open(url));
        }
    }

    // ---- Sources --------------------------------------------------------------------------

    pub fn active_source(&self) -> Source {
        self.current.as_ref().map_or(Source::Local, source_for)
    }

    pub fn choose_source(&mut self, source: Source) {
        self.overlays
            .retain(|overlay| !matches!(overlay.dialog, Dialog::Address { .. }));
        self.loading = None;
        if source == Source::Local {
            let folder = std::env::current_dir()
                .ok()
                .and_then(|path| Url::from_directory_path(path).ok());
            match folder {
                Some(url) => self.request(Action::OpenRoot(url)),
                None => self.push(Dialog::Problem {
                    problem: t().no_current_folder.problem(),
                    retry: None,
                }),
            }
            return;
        }
        let address = match &self.current {
            Some(url) if source_for(url) == source => location_label(url),
            _ => self
                .last_addresses
                .get(&source)
                .cloned()
                .or_else(|| {
                    self.saved_sources
                        .recent()
                        .iter()
                        .find(|url| source_for(url) == source)
                        .map(location_label)
                })
                .unwrap_or_else(|| address_prefix(source).to_owned()),
        };
        self.edit_address(source, &address);
    }

    pub fn edit_address(&mut self, source: Source, address: &str) {
        let mut form = Form::default();
        form.input.insert(address);
        self.push(Dialog::Address { source, form });
    }

    /// An explicit address takes priority over the last successful source.
    pub fn start(&mut self, address: Option<&str>) {
        let Some(address) = address else {
            if let Some(url) = self.saved_sources.recent().first().cloned() {
                return self.request(Action::OpenRoot(url));
            }
            return self.choose_source(Source::Local);
        };
        let source = if is_github_page(address) {
            Source::Github
        } else {
            Source::Http
        };
        self.edit_address(source, address);
        self.submit_address();
    }

    pub fn open_saved_source(&mut self, index: usize) {
        let url = self
            .saved_sources
            .rows()
            .nth(index)
            .map(|(_, url)| url.clone());
        if let Some(url) = url {
            self.overlays.pop();
            self.request(Action::OpenRoot(url));
        }
    }

    pub fn add_current_favorite(&mut self) {
        if let Some(url) = self
            .current
            .as_ref()
            .filter(|url| self.saved_sources.can_favorite(url))
        {
            match self.saved_sources.add_favorite(url) {
                Ok(()) => self.move_saved_cursor(isize::MIN),
                Err(_) => self.say(Tone::Failure, t().saved_sources_write_failed),
            }
        }
    }

    pub fn remove_favorite(&mut self, index: usize) {
        let url = self
            .saved_sources
            .rows()
            .nth(index)
            .filter(|(favorite, _)| *favorite)
            .map(|(_, url)| url.clone());
        if let Some(url) = url {
            match self.saved_sources.remove_favorite(&url) {
                Ok(()) => self.move_saved_cursor(0),
                Err(_) => self.say(Tone::Failure, t().saved_sources_write_failed),
            }
        }
    }

    pub fn move_saved_cursor(&mut self, step: isize) {
        if let Some(Overlay {
            dialog: Dialog::SavedSources { cursor },
            button,
            ..
        }) = self.overlays.last_mut()
        {
            *cursor = cursor
                .saturating_add_signed(step)
                .min(self.saved_sources.rows().count().saturating_sub(1));
            *button = None;
        }
    }

    pub fn submit_address(&mut self) {
        let Some(Overlay {
            dialog: Dialog::Address { source, form },
            button,
            ..
        }) = self.overlays.last_mut()
        else {
            return;
        };
        let text = form.input.text.trim();
        let action = if *source == Source::Github || is_github_page(text) {
            github_url(text).map(Action::OpenGithub)
        } else {
            normalize_url(text).map(Action::OpenRoot)
        };
        *button = None;
        match action {
            Ok(action) => {
                form.problem = None;
                // An address typed again is loaded again.
                self.listings.remove(action.url());
                self.trees.remove(action.url());
                self.request(action);
            }
            Err(problem) => form.problem = Some(problem),
        }
    }

    fn address_form(&mut self) -> Option<&mut Form> {
        match self.overlays.last_mut() {
            Some(Overlay {
                dialog: Dialog::Address { form, .. },
                ..
            }) => Some(form),
            _ => None,
        }
    }

    /// Leaving the address without any folder behind it falls back to the local one.
    pub fn close_address(&mut self) {
        self.overlays.pop();
        if self.current.is_none() {
            self.choose_source(Source::Local);
        }
    }

    // ---- Credentials ----------------------------------------------------------------------

    pub fn submit_login(&mut self) {
        match self.overlays.pop().map(|overlay| overlay.dialog) {
            Some(Dialog::Username { action, mut form }) => self.push(Dialog::Password {
                action,
                username: form.input.take(),
                form: Form::default(),
            }),
            Some(Dialog::Password {
                action,
                username,
                mut form,
            }) => {
                let scope = if action.opens_folder() {
                    action.url().clone()
                } else {
                    action.url().join("./").expect("a file URL has a parent")
                };
                self.repo.authenticate(scope, username, form.input.take());
                self.request(action);
                self.load_descriptions();
            }
            _ => {}
        }
    }

    pub fn cancel_login(&mut self) {
        let overlay = self.overlays.pop();
        self.say(Tone::Neutral, t().login_canceled);
        let Some(Dialog::Username { action, .. } | Dialog::Password { action, .. }) =
            overlay.map(|overlay| overlay.dialog)
        else {
            return;
        };
        match action {
            Action::RunSeriesStep(_) => self.end_series(),
            // The sheet waits for a code that will not come.
            Action::Read(_) => {
                self.overlays.pop();
            }
            _ if self.current.is_none() && self.overlays.is_empty() => {
                self.choose_source(Source::Local)
            }
            _ => {}
        }
    }

    // ---- Descriptions and code ------------------------------------------------------------

    fn load_descriptions(&mut self) {
        self.description_generation = self.description_generation.wrapping_add(1);
        self.descriptions.clear();
        self.load_missing_descriptions();
    }

    /// The filter and the search change which scripts are listed: what is known stays known.
    fn load_missing_descriptions(&mut self) {
        let mut urls = Vec::new();
        for row in &self.rows {
            let Row::Entry(index) = row else { continue };
            if let Some(sidecar) = self.sidecars.get(&self.entries[*index].url) {
                if !self.descriptions.contains_key(sidecar) && !urls.contains(sidecar) {
                    urls.push(sidecar.clone());
                }
            }
        }
        let _ = self.loader.requests.send(description::Request::Replace(
            self.description_generation,
            Arc::new(self.repo.clone()),
            urls,
        ));
    }

    /// A result found beyond the folder gets its description once the user looks at it.
    fn describe(&mut self, entry: &Entry) {
        let found = self
            .wide
            .as_mut()
            .and_then(|wide| wide.sidecars.remove(&entry.url))
            .filter(|_| !self.sidecars.contains_key(&entry.url));
        if let Some(sidecar) = found {
            self.sidecars.insert(entry.url.clone(), sidecar.clone());
            let _ = self.loader.requests.send(description::Request::Add(
                self.description_generation,
                Arc::new(self.repo.clone()),
                sidecar,
            ));
        }
    }

    /// `None` when the script has no description beside it.
    pub fn description(&self, entry: &Entry) -> Option<&str> {
        let sidecar = self.sidecars.get(&entry.url)?;
        Some(match self.descriptions.get(sidecar) {
            Some(Ok(text)) if text.is_empty() => t().description_empty,
            Some(Ok(text) | Err(text)) => text,
            None => t().description_loading,
        })
    }

    pub fn summary(&self, entry: &Entry) -> Option<&str> {
        let sidecar = self.sidecars.get(&entry.url)?;
        let text = self.descriptions.get(sidecar)?.as_ref().ok()?;
        text.lines().find(|line| !line.trim().is_empty())
    }

    fn description_is_ready(&self, entry: &Entry) -> bool {
        self.sidecars
            .get(&entry.url)
            .is_some_and(|sidecar| self.descriptions.contains_key(sidecar))
    }

    /// Prepare the page shown beside the list. Local files are read as the highlight moves;
    /// a server is only contacted when the user opens the script.
    pub fn update_preview(&mut self) {
        let Some(entry) = self.highlighted().filter(|entry| !entry.directory).cloned() else {
            self.preview = None;
            return;
        };
        if self
            .preview
            .as_ref()
            .is_none_or(|preview| preview.url != entry.url)
        {
            let contents = if entry.url.scheme() == "file" {
                self.describe(&entry);
                Some(match self.repo.read(&entry.url) {
                    Ok(code) => Ok(Arc::new(code)),
                    Err(FetchError::Failed(problem)) => Err(problem),
                    Err(FetchError::Unauthorized) => Err(t().invalid_path.problem()),
                })
            } else {
                None
            };
            if let Some(sidecar) = self.sidecars.get(&entry.url) {
                let _ = self.loader.requests.send(description::Request::Prioritize(
                    self.description_generation,
                    sidecar.clone(),
                ));
            }
            self.preview = Some(Preview {
                url: entry.url.clone(),
                contents,
                reader: Reader::default(),
                described: false,
            });
            self.fill_preview(&entry);
        }
        let described = self.description_is_ready(&entry);
        let known = self.codes.get(&entry.url).cloned();
        let preview = self.preview.as_mut().expect("preview was just set");
        if preview.contents.is_none() && known.is_some() {
            preview.contents = known.map(Ok);
        } else if preview.described == described {
            return;
        }
        preview.described = described;
        self.fill_preview(&entry);
    }

    fn fill_preview(&mut self, entry: &Entry) {
        let description = self.description(entry).map(str::to_owned);
        if let Some(preview) = &mut self.preview {
            let code = match &preview.contents {
                Some(Ok(code)) => Some(code.as_ref()),
                _ => None,
            };
            preview.reader.set_lines(page(description.as_deref(), code));
        }
    }

    pub fn read(&mut self, entry: Entry, in_series: bool) {
        let options = match self.overlays.last() {
            Some(Overlay {
                dialog: Dialog::Series { options, .. },
                ..
            }) if in_series => options.get(&entry.url).cloned().unwrap_or_default(),
            _ => RunOptions::default(),
        };
        self.describe(&entry);
        let sudo_available = !in_series && shell(&entry).is_some_and(can_use_sudo);
        self.push(Dialog::Script(Sheet {
            entry: entry.clone(),
            contents: Contents::Loading,
            reader: Reader::default(),
            options,
            sudo_available,
            elevate: false,
            in_series,
            described: false,
        }));
        self.request(Action::Read(entry));
    }

    pub fn read_direct(&mut self, entry: Entry) {
        if github_contents(&entry.url).is_some() {
            self.request(Action::ResolveScript(entry));
        } else {
            self.read(entry, false);
        }
    }

    fn sheet(&mut self) -> Option<&mut Sheet> {
        self.overlays
            .iter_mut()
            .rev()
            .find_map(|overlay| match &mut overlay.dialog {
                Dialog::Script(sheet) => Some(sheet),
                _ => None,
            })
    }

    fn show_code(&mut self, url: &Url, contents: Contents) {
        if let Contents::Ready(code) = &contents {
            self.last_read.insert(url.clone(), code.clone());
        }
        for overlay in &mut self.overlays {
            match &mut overlay.dialog {
                Dialog::Script(sheet) if sheet.entry.url == *url => {
                    sheet.contents = contents;
                    overlay.asked = None;
                    break;
                }
                _ => {}
            }
        }
        self.fill_sheet();
    }

    fn fill_sheet(&mut self) {
        let Some(entry) = self.sheet().map(|sheet| sheet.entry.clone()) else {
            return;
        };
        let description = self.description(&entry).map(str::to_owned);
        let described = self.description_is_ready(&entry);
        if let Some(sheet) = self.sheet() {
            let code = match &sheet.contents {
                Contents::Ready(code) => Some(code.as_ref()),
                _ => None,
            };
            let lines = page(description.as_deref(), code);
            sheet.reader.set_lines(lines);
            sheet.described = described;
        }
    }

    /// A description may arrive after the sheet was opened.
    pub fn update_sheet(&mut self) {
        let Some(entry) = self.sheet().map(|sheet| sheet.entry.clone()) else {
            return;
        };
        if self.description_is_ready(&entry) && self.sheet().is_some_and(|sheet| !sheet.described) {
            self.fill_sheet();
        }
    }

    pub fn retry_reading(&mut self) {
        if let Some(sheet) = self.sheet() {
            sheet.contents = Contents::Loading;
            let entry = sheet.entry.clone();
            self.request(Action::Read(entry));
        }
    }

    pub fn ready_script<'a>(&self, sheet: &'a Sheet) -> Option<&'a Arc<Code>> {
        match &sheet.contents {
            Contents::Ready(code)
                if !code.truncated() && self.interpreters.supports(&sheet.entry) =>
            {
                Some(code)
            }
            _ => None,
        }
    }

    /// The script on screen, if it can be run from there.
    pub fn runnable(&self, sheet: &Sheet) -> Option<Arc<Code>> {
        if sheet.in_series || (sheet.elevate && !sheet.options.environment.is_empty()) {
            return None;
        }
        self.ready_script(sheet).cloned()
    }

    pub fn configure_run(&mut self) {
        let Some(Overlay {
            dialog: Dialog::Script(sheet),
            ..
        }) = self.overlays.last()
        else {
            return;
        };
        if self.ready_script(sheet).is_none() {
            return;
        }
        let editor = OptionsEditor::new(sheet.options.clone());
        for overlay in &mut self.overlays {
            overlay.asked = None;
        }
        self.push(Dialog::Options(editor));
    }

    pub fn toggle_sudo(&mut self) {
        if let Some(Overlay {
            dialog: Dialog::Script(sheet),
            asked,
            ..
        }) = self.overlays.last_mut()
        {
            if sheet.sudo_available
                && matches!(&sheet.contents, Contents::Ready(code) if !code.truncated())
            {
                sheet.elevate = !sheet.elevate;
                *asked = None;
            }
        }
    }

    pub fn apply_options(&mut self) {
        let Some(Overlay {
            dialog: Dialog::Options(editor),
            ..
        }) = self.overlays.last_mut()
        else {
            return;
        };
        let options = std::mem::take(&mut editor.options);
        self.overlays.pop();
        if let Some((
            Overlay {
                dialog: Dialog::Script(sheet),
                ..
            },
            parents,
        )) = self.overlays.split_last_mut()
        {
            if let Some(Overlay {
                dialog: Dialog::Series { options: batch, .. },
                ..
            }) = parents.last_mut().filter(|_| sheet.in_series)
            {
                batch.insert(sheet.entry.url.clone(), options.clone());
            }
            sheet.options = options;
        }
    }

    // ---- Running --------------------------------------------------------------------------

    pub fn run_sheet(&mut self) {
        let Some(Overlay {
            dialog: Dialog::Script(sheet),
            ..
        }) = self.overlays.last()
        else {
            return;
        };
        let Some(code) = self.runnable(sheet) else {
            return;
        };
        let entry = sheet.entry.clone();
        let options = sheet.options.clone();
        let elevate = sheet.elevate;
        if !self.accept_answer() {
            return;
        }
        // A local script runs from its own file: what was read must still be there.
        if entry.url.scheme() == "file" {
            match self.repo.read(&entry.url) {
                Ok(now) if now == *code => {}
                Ok(now) => {
                    self.show_code(&entry.url, Contents::Ready(Arc::new(now)));
                    return self.say(Tone::Failure, t().changed_since_read);
                }
                Err(_) => return self.retry_reading(),
            }
        }
        self.overlays.pop();
        self.run = Some(Run {
            entry,
            code,
            series: None,
            options,
            elevate,
        });
    }

    pub fn toggle(&mut self) {
        let Some(entry) = self.highlighted().filter(|entry| is_script(entry)).cloned() else {
            return;
        };
        match self.selection.iter().position(|item| item.url == entry.url) {
            Some(index) => {
                self.selection.remove(index);
            }
            None => self.selection.push(entry),
        }
        self.cleared.clear();
    }

    pub fn edit_series(&mut self, edit: SeriesEdit) {
        let Some(Overlay {
            dialog: Dialog::Series { cursor, options },
            button,
            asked,
        }) = self.overlays.last_mut()
        else {
            return;
        };
        let Some(last) = self.selection.len().checked_sub(1) else {
            return;
        };
        match edit {
            SeriesEdit::MoveUp if *cursor > 0 => {
                self.selection.swap(*cursor, *cursor - 1);
                *cursor -= 1;
            }
            SeriesEdit::MoveDown if *cursor < last => {
                self.selection.swap(*cursor, *cursor + 1);
                *cursor += 1;
            }
            SeriesEdit::Remove => {
                let removed = self.selection.remove(*cursor);
                options.remove(&removed.url);
                *cursor = (*cursor).min(last.saturating_sub(1));
            }
            _ => return,
        }
        self.cleared.clear();
        *button = None;
        *asked = None;
        if self.selection.is_empty() {
            self.overlays.pop();
        }
    }

    /// Clearing can be undone with the same key until the selection changes.
    pub fn clear_selection(&mut self) {
        if self.selection.is_empty() {
            std::mem::swap(&mut self.selection, &mut self.cleared);
            return;
        }
        self.cleared = std::mem::take(&mut self.selection);
        let key = (t().key)(crossterm::event::KeyCode::Char('c'));
        self.say(
            Tone::Neutral,
            (t().selection_cleared)(self.cleared.len(), &key),
        );
    }

    /// Checked scripts first; without any, the highlighted one.
    pub fn confirm_run(&mut self) {
        if !self.selection.is_empty() {
            self.push(Dialog::Series {
                cursor: 0,
                options: HashMap::new(),
            });
        } else if let Some(entry) = self.highlighted().filter(|e| is_script(e)).cloned() {
            self.read(entry, false);
        } else {
            self.say(Tone::Neutral, t().nothing_to_run);
        }
    }

    /// An answer that comes too early is ignored, and the wait starts again.
    pub fn accept_answer(&mut self) -> bool {
        self.overlays.last_mut().is_some_and(|overlay| {
            let accepted = overlay.answerable();
            if !accepted {
                overlay.asked = Some(Instant::now());
            }
            accepted
        })
    }

    pub fn start_series(&mut self) {
        let options = match self.overlays.pop() {
            Some(Overlay {
                dialog: Dialog::Series { options, .. },
                ..
            }) => options,
            _ => HashMap::new(),
        };
        if !self.selection.is_empty() {
            self.series = Some(Series {
                entries: self.selection.clone(),
                steps: Vec::new(),
                stop_on_error: self.stop_on_error,
                options,
            });
        }
    }

    /// The next script to hand to the console, once nothing else needs the screen.
    pub fn next_run(&mut self) -> Option<Run> {
        if self.run.is_none() && self.loading.is_none() && self.overlays.is_empty() {
            let next = self
                .series
                .as_ref()
                .and_then(|series| series.entries.get(series.steps.len()))
                .cloned();
            if let Some(entry) = next {
                self.request(Action::RunSeriesStep(entry));
            }
        }
        self.run.take()
    }

    fn start_series_step(&mut self, entry: Entry, code: Arc<Code>) {
        let read = self.last_read.get(&entry.url);
        let refusal = if code.truncated() {
            Some((t().code_truncated)(code.bytes.len() as u64))
        } else if read.is_some_and(|read| *read != code) {
            Some(t().changed_before_series.problem())
        } else {
            None
        };
        if let Some(problem) = refusal {
            let result = StepResult::NotStarted(problem);
            return self.end_series_step(entry, result, Duration::ZERO, String::new());
        }
        if let Some(series) = &mut self.series {
            let options = series.options.remove(&entry.url).unwrap_or_default();
            self.run = Some(Run {
                entry,
                code,
                series: Some((series.steps.len() + 1, series.entries.len())),
                options,
                elevate: false,
            });
        }
    }

    pub fn finish_run(&mut self, run: Run, outcome: Result<Outcome, Problem>) {
        if let Some(journal) = &self.journal {
            let result = match &outcome {
                Ok(outcome) => ResultStatus::exited(outcome.code, outcome.duration),
                Err(_) => ResultStatus::NoExitStatus,
            };
            if journal.record(&run.entry, result).is_err() {
                self.journal_write_failed = true;
            }
        }
        self.needs_clear = true;
        // The next reading must see the script as it is then.
        self.codes.remove(&run.entry.url);
        self.preview = None;
        let outcome = match outcome {
            Ok(outcome) => outcome,
            Err(problem) if run.series.is_some() => {
                return self.end_series_step(
                    run.entry,
                    StepResult::NotStarted(problem),
                    Duration::ZERO,
                    String::new(),
                )
            }
            Err(problem) => {
                return self.push(Dialog::Problem {
                    problem,
                    retry: None,
                })
            }
        };
        if run.series.is_some() {
            let result = match outcome.code {
                0 => StepResult::Finished,
                code => StepResult::Failed(code),
            };
            return self.end_series_step(run.entry, result, outcome.duration, outcome.output);
        }
        if outcome.rerun {
            return self.read(run.entry, false);
        }
        match outcome.code {
            0 => self.say(
                Tone::Success,
                (t().run_finished)(&run.entry.name, outcome.duration),
            ),
            code => self.say(
                Tone::Failure,
                (t().run_failed)(&run.entry.name, code, outcome.duration),
            ),
        }
    }

    fn end_series_step(
        &mut self,
        entry: Entry,
        result: StepResult,
        duration: Duration,
        output: String,
    ) {
        let Some(series) = self.series.as_mut() else {
            return;
        };
        let failed = !matches!(result, StepResult::Finished);
        series.steps.push(Step {
            entry,
            result,
            duration,
            output,
        });
        if failed && series.stop_on_error || series.steps.len() == series.entries.len() {
            self.end_series();
        }
    }

    /// Report every script of the series, including those that were not reached.
    fn end_series(&mut self) {
        let Some(series) = self.series.take() else {
            return;
        };
        let mut steps = series.steps;
        for entry in series.entries.into_iter().skip(steps.len()) {
            steps.push(Step {
                entry,
                result: StepResult::NotRun,
                duration: Duration::ZERO,
                output: String::new(),
            });
        }
        let cursor = steps
            .iter()
            .position(|step| {
                matches!(
                    step.result,
                    StepResult::Failed(_) | StepResult::NotStarted(_)
                )
            })
            .unwrap_or(0);
        self.push(Dialog::Report(Report { steps, cursor }));
    }

    /// Open the output of a step, or the reason why there is none.
    pub fn show_output(&mut self) {
        let Some(Overlay {
            dialog: Dialog::Report(report),
            ..
        }) = self.overlays.last()
        else {
            return;
        };
        let Some(step) = report.steps.get(report.cursor) else {
            return;
        };
        let dialog = match &step.result {
            StepResult::NotRun => return,
            StepResult::NotStarted(problem) => Dialog::Problem {
                problem: problem.clone(),
                retry: None,
            },
            _ => {
                let text = if step.output.trim().is_empty() {
                    t().no_output
                } else {
                    &step.output
                };
                Dialog::Output {
                    name: step.entry.name.clone(),
                    text: step.output.clone(),
                    reader: Reader::new(
                        text.lines()
                            .map(|line| Line::Output(line.to_owned()))
                            .collect(),
                    ),
                }
            }
        };
        self.push(dialog);
    }

    pub fn show_journal(&mut self) {
        let text = t();
        let mut lines = Vec::new();
        if self.journal_write_failed {
            lines.push(text.journal_not_written.to_owned());
            lines.push(String::new());
        }
        match self
            .journal
            .as_ref()
            .and_then(|journal| journal.records().ok())
        {
            Some(records) if records.is_empty() => lines.push(text.journal_empty.to_owned()),
            Some(records) => {
                for record in records {
                    let result = match record.result {
                        ResultStatus::Exited {
                            exit_code,
                            duration_ms,
                        } => format!(
                            "{} · {}",
                            (text.exit_code)(exit_code),
                            (text.duration)(Duration::from_millis(duration_ms))
                        ),
                        ResultStatus::NoExitStatus => text.journal_no_exit_status.to_owned(),
                    };
                    let timestamp = journal::single_line(&record.recorded_at_utc);
                    let seconds = timestamp
                        .split_once('.')
                        .map_or(timestamp.as_str(), |(head, _)| head);
                    lines.extend([
                        format!(
                            "{} UTC  {}",
                            seconds.replace('T', " "),
                            journal::single_line(&record.script)
                        ),
                        result,
                        journal::single_line(&record.source),
                        String::new(),
                    ]);
                }
            }
            None => lines.push(text.journal_unavailable.to_owned()),
        }
        let reader = Reader::new(lines.into_iter().map(Line::Output).collect());
        self.push(Dialog::Journal(reader));
    }

    // ---- Dialogs, focus and messages ------------------------------------------------------

    pub fn push(&mut self, dialog: Dialog) {
        // Running or leaving is never the default answer: Enter alone goes back.
        let button = match &dialog {
            Dialog::Address { .. }
            | Dialog::SavedSources { .. }
            | Dialog::Username { .. }
            | Dialog::Password { .. }
            | Dialog::Options(_)
            | Dialog::Series { .. }
            | Dialog::Report(_) => None,
            _ => Some(0),
        };
        self.overlays.push(Overlay {
            dialog,
            button,
            asked: None,
        });
    }

    pub fn ask_to_quit(&mut self) {
        if self.selection.is_empty() {
            self.quit = true;
        } else {
            self.push(Dialog::Quit);
        }
    }

    pub fn focus(&mut self, focus: Focus) {
        self.focus = focus;
        self.focus_index = match focus {
            Focus::Sources => self.active_source() as usize,
            // The current folder is the last segment.
            Focus::Path => usize::MAX,
            _ => 0,
        };
    }

    pub fn say(&mut self, tone: Tone, text: impl Into<String>) {
        self.notice = Some(Notice {
            tone,
            text: text.into(),
        });
    }

    pub fn loading_label(&self) -> Option<String> {
        let loading = self.loading.as_ref()?;
        Some((t().loading)(&short_label(loading.action.url())))
    }
}

fn fetch(repo: &Repository, action: &Action) -> Result<Fetched, FetchError> {
    match action {
        Action::Open(url) | Action::OpenRoot(url) => repo
            .list(url)
            .map(|entries| Fetched::Folder(url.clone(), entries)),
        Action::OpenGithub(url) => {
            let url = repo.resolve_github_url(url)?;
            repo.list(&url).map(|entries| Fetched::Folder(url, entries))
        }
        Action::SearchFurther(url) => repo.tree(url).map(Fetched::Tree),
        Action::ResolveScript(entry) => {
            let mut entry = entry.clone();
            entry.url = repo.resolve_github_url(&entry.url)?;
            Ok(Fetched::Script(entry))
        }
        Action::Read(entry) | Action::RunSeriesStep(entry) => repo
            .read(&entry.url)
            .map(|code| Fetched::File(Arc::new(code))),
    }
}

/// A GitHub page is not a file index: its address means the repository.
fn is_github_page(address: &str) -> bool {
    normalize_url(address).is_ok_and(|url| url.host_str() == Some("github.com"))
}

fn address_prefix(source: Source) -> &'static str {
    match source {
        Source::Github => "https://github.com/",
        _ => "https://",
    }
}

/// A local source is opened in a folder but can be browsed up to the root of its disk.
fn local_root(url: &Url) -> Option<Url> {
    let path = url.to_file_path().ok()?;
    Url::from_directory_path(path.ancestors().last()?).ok()
}
