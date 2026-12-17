use crate::{
    description,
    input::Input,
    location::{location_label, source_for, Source, SOURCES},
    repository::{
        is_github_api, local_listing, parse_github_listing, parse_listing, Entry, FetchError,
        Repository,
    },
    script::{is_script, run_script, Interpreters},
};
use ratatui::widgets::ListState;
use std::{collections::HashMap, sync::Arc};
use url::Url;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    Sources,
    Location,
    Filter,
    Contents,
    Controls,
}

#[derive(Clone)]
pub enum Action {
    Open(Url),
    OpenRoot(Url),
    Run(Entry),
    RunBatch(Entry),
}
pub enum Mode {
    Url,
    Browsing,
    Username(Action),
    Password(Action, String),
    Confirm(Entry),
    ConfirmBatch,
    Message,
}
pub struct BatchRun {
    pub entries: Vec<Entry>,
    pub next: usize,
    pub failures: Vec<String>,
    pub stop_on_error: bool,
}
pub type ScriptRunner<'a> = dyn FnMut(&Entry, &[u8], bool, bool) -> Result<(), String> + 'a;

pub struct App {
    pub repo: Repository,
    pub root: Option<Url>,
    pub current: Option<Url>,
    pub entries: Vec<Entry>,
    pub all_entries: Vec<Entry>,
    pub interpreters: Interpreters,
    pub show_all: bool,
    pub descriptions: HashMap<Url, Result<String, String>>,
    pub loader: description::Loader,
    pub description_generation: u64,
    pub description_focus: Option<Url>,
    pub description_scroll: usize,
    pub screen_needs_redraw: bool,
    pub state: ListState,
    pub mode: Mode,
    pub input: Input,
    pub input_source: Source,
    pub focus: Focus,
    pub source_cursor: Source,
    pub control_focus: usize,
    pub dialog_focus: usize,
    pub auth_focus: usize,
    pub icons: bool,
    pub message: String,
    pub selected_scripts: Vec<Entry>,
    pub stop_on_error: bool,
    pub batch: Option<BatchRun>,
    pub batch_scroll: usize,
}
impl App {
    pub fn new() -> Result<Self, String> {
        Ok(Self {
            repo: Repository::new()?,
            root: None,
            current: None,
            entries: vec![],
            all_entries: vec![],
            interpreters: Interpreters::detect(),
            show_all: false,
            descriptions: HashMap::new(),
            loader: description::Loader::new(),
            description_generation: 0,
            description_focus: None,
            description_scroll: 0,
            screen_needs_redraw: false,
            state: ListState::default(),
            mode: Mode::Url,
            input: Input::default(),
            input_source: Source::Http,
            focus: Focus::Contents,
            source_cursor: Source::Local,
            control_focus: 0,
            dialog_focus: 0,
            auth_focus: 0,
            icons: std::env::var_os("MYEASYTOOLKIT_ASCII").is_none()
                && std::env::var("TERM").as_deref() != Ok("dumb"),
            message: String::new(),
            selected_scripts: Vec::new(),
            stop_on_error: true,
            batch: None,
            batch_scroll: 0,
        })
    }
    pub fn action(&mut self, action: Action) {
        self.action_with_runner(action, &mut run_script);
    }
    pub fn action_with_runner(&mut self, action: Action, runner: &mut ScriptRunner<'_>) {
        let url = match &action {
            Action::Open(url) | Action::OpenRoot(url) => url,
            Action::Run(entry) | Action::RunBatch(entry) => &entry.url,
        };
        let is_new_root = matches!(action, Action::OpenRoot(_));
        let result = if url.scheme() == "file" {
            match &action {
                Action::Open(_) | Action::OpenRoot(_) => local_listing(url)
                    .map(|entries| (Vec::new(), Some(entries)))
                    .map_err(FetchError::Message),
                Action::Run(_) | Action::RunBatch(_) => Ok((Vec::new(), None)),
            }
        } else if is_github_api(url) && matches!(action, Action::Run(_) | Action::RunBatch(_)) {
            self.repo.fetch_github_script(url).map(|data| (data, None))
        } else {
            self.repo.fetch(url).map(|data| (data, None))
        };
        match result {
            Ok((data, local_entries)) => match action {
                Action::Open(url) | Action::OpenRoot(url) => {
                    self.all_entries = if let Some(entries) = local_entries {
                        entries
                    } else if is_github_api(&url) {
                        match parse_github_listing(&url, &data) {
                            Ok(entries) => entries,
                            Err(error) => {
                                self.error(error);
                                return;
                            }
                        }
                    } else {
                        parse_listing(&url, &String::from_utf8_lossy(&data))
                    };
                    self.current = Some(url.clone());
                    self.source_cursor = source_for(&url);
                    self.focus = Focus::Contents;
                    if is_new_root || self.root.is_none() {
                        self.root = Some(url);
                    }
                    self.state.select(None);
                    self.apply_filter();
                    self.load_descriptions();
                    self.input.clear();
                    self.message.clear();
                    self.mode = Mode::Browsing;
                }
                Action::Run(entry) => {
                    self.mode = Mode::Browsing;
                    self.screen_needs_redraw = true;
                    if let Err(e) = runner(&entry, &data, true, true) {
                        self.error(e);
                    }
                }
                Action::RunBatch(entry) => {
                    self.screen_needs_redraw = true;
                    let wait = self
                        .batch
                        .as_ref()
                        .is_some_and(|batch| batch.next + 1 == batch.entries.len());
                    let stop_on_error =
                        self.batch.as_ref().is_some_and(|batch| batch.stop_on_error);
                    let result = runner(&entry, &data, wait, stop_on_error);
                    self.finish_batch_step(&entry, result);
                }
            },
            Err(FetchError::Unauthorized) => {
                self.input.clear();
                self.auth_focus = 0;
                self.mode = Mode::Username(action);
            }
            Err(FetchError::Message(e)) if is_new_root && url.scheme() != "file" => {
                self.auth_focus = 0;
                if self.input.text.is_empty() {
                    self.input.insert(&location_label(url));
                }
                self.message = e;
                self.mode = Mode::Url;
            }
            Err(FetchError::Message(e)) => match action {
                Action::RunBatch(entry) => self.finish_batch_step(&entry, Err(e)),
                _ => self.error(e),
            },
        }
    }
    pub fn apply_filter(&mut self) {
        let selected = self
            .state
            .selected()
            .and_then(|i| self.entries.get(i))
            .map(|entry| entry.url.clone());
        self.entries = self
            .all_entries
            .iter()
            .filter(|entry| {
                if description::protected(entry) {
                    return false;
                }
                if self.show_all {
                    return true;
                }
                let hidden =
                    entry.name.starts_with('.') || description::leaf(entry).starts_with('.');
                !hidden && (entry.directory || self.interpreters.supports(entry))
            })
            .cloned()
            .collect();
        self.state.select(
            selected
                .and_then(|url| self.entries.iter().position(|entry| entry.url == url))
                .or_else(|| (!self.entries.is_empty()).then_some(0)),
        );
        self.description_focus = None;
        self.description_scroll = 0;
    }
    pub fn load_descriptions(&mut self) {
        self.description_generation = self.description_generation.wrapping_add(1);
        self.descriptions.clear();
        self.description_focus = None;
        self.description_scroll = 0;
        let mut urls = Vec::new();
        for entry in &self.entries {
            if is_script(entry) && !description::protected(entry) {
                if let Some(sidecar) = description::sidecar(entry, &self.all_entries) {
                    if !urls.contains(&sidecar.url) {
                        urls.push(sidecar.url.clone());
                    }
                }
            }
        }
        let _ = self.loader.requests.send(description::Request::Replace(
            self.description_generation,
            Arc::new(self.repo.clone()),
            urls,
        ));
    }
    pub fn update_descriptions(&mut self) {
        while let Ok((generation, url, result)) = self.loader.results.try_recv() {
            if generation == self.description_generation {
                self.descriptions.insert(url, result);
            }
        }
        let focus = self
            .state
            .selected()
            .and_then(|i| self.entries.get(i))
            .map(|entry| entry.url.clone());
        if focus != self.description_focus {
            self.description_focus = focus;
            self.description_scroll = 0;
            if let Some(entry) = self.state.selected().and_then(|i| self.entries.get(i)) {
                if let Some(sidecar) = description::sidecar(entry, &self.all_entries) {
                    let _ = self.loader.requests.send(description::Request::Prioritize(
                        self.description_generation,
                        sidecar.url.clone(),
                    ));
                }
            }
        }
    }
    pub fn description(&self, entry: &Entry) -> Option<&Result<String, String>> {
        let sidecar = description::sidecar(entry, &self.all_entries)?;
        self.descriptions.get(&sidecar.url)
    }
    pub fn description_text(&self) -> String {
        let Some(entry) = self.state.selected().and_then(|i| self.entries.get(i)) else {
            return "Sélectionnez un script pour afficher sa description.".into();
        };
        if !is_script(entry) {
            return "Sélectionnez un script pour afficher sa description.".into();
        }
        if description::sidecar(entry, &self.all_entries).is_none() {
            return "Aucune description associée à ce script.".into();
        }
        match self.description(entry) {
            Some(Ok(text)) if text.is_empty() => "La description est vide.".into(),
            Some(Ok(text)) => text.clone(),
            Some(Err(error)) => error.clone(),
            None => "Chargement de la description…".into(),
        }
    }
    pub fn toggle_script(&mut self) {
        let Some(entry) = self.state.selected().and_then(|i| self.entries.get(i)) else {
            return;
        };
        if !is_script(entry) {
            return;
        }
        if let Some(index) = self
            .selected_scripts
            .iter()
            .position(|item| item.url == entry.url)
        {
            self.selected_scripts.remove(index);
        } else {
            self.selected_scripts.push(entry.clone());
        }
    }
    pub fn confirm_batch(&mut self) {
        if !self.selected_scripts.is_empty() {
            self.batch_scroll = 0;
            self.dialog_focus = 0;
            self.mode = Mode::ConfirmBatch;
        } else {
            self.error("Sélectionnez au moins un script avec sa case ou la barre d’espace.".into());
        }
    }
    pub fn start_batch(&mut self) {
        if !self.selected_scripts.is_empty() {
            self.batch = Some(BatchRun {
                entries: self.selected_scripts.clone(),
                next: 0,
                failures: Vec::new(),
                stop_on_error: self.stop_on_error,
            });
            self.mode = Mode::Browsing;
        }
    }
    pub fn advance_batch(&mut self) {
        self.advance_batch_with(&mut run_script);
    }
    pub fn advance_batch_with(&mut self, runner: &mut ScriptRunner<'_>) {
        if matches!(self.mode, Mode::Browsing) {
            if let Some(entry) = self
                .batch
                .as_ref()
                .and_then(|batch| batch.entries.get(batch.next))
                .cloned()
            {
                self.action_with_runner(Action::RunBatch(entry), runner);
            }
        }
    }
    pub fn finish_batch_step(&mut self, entry: &Entry, result: Result<(), String>) {
        let Some(batch) = self.batch.as_mut() else {
            return;
        };
        let failed = result.is_err();
        if let Err(error) = result {
            batch
                .failures
                .push(format!("{} : {error}", location_label(&entry.url)));
        }
        batch.next += 1;
        if (failed && batch.stop_on_error) || batch.next == batch.entries.len() {
            let batch = self.batch.take().expect("batch exists");
            let skipped = batch.entries.len() - batch.next;
            let mut summary = format!(
                "{} script(s) traité(s) sur {}. {} échec(s).",
                batch.next,
                batch.entries.len(),
                batch.failures.len()
            );
            if skipped > 0 {
                summary.push_str(&format!(" {skipped} script(s) non lancé(s)."));
            }
            if let Some(error) = batch.failures.last() {
                summary.push_str(&format!("\nDernière erreur : {error}"));
            }
            self.error(summary);
        } else {
            self.mode = Mode::Browsing;
        }
    }
    pub fn cancel_auth(&mut self) {
        self.input.clear();
        if self.batch.take().is_some() {
            self.error(
                "Exécution interrompue : authentification annulée. La sélection est conservée."
                    .into(),
            );
        } else {
            self.mode = if self.current.is_some() {
                Mode::Browsing
            } else {
                Mode::Url
            };
        }
    }
    pub fn select_source(&mut self, source: Source) {
        self.auth_focus = 0;
        self.message.clear();
        self.input.clear();
        self.input_source = source;
        self.source_cursor = source;
        if source == Source::Local {
            match std::env::current_dir()
                .ok()
                .and_then(|p| Url::from_directory_path(p).ok())
            {
                Some(url) => {
                    let filesystem_root = url.to_file_path().ok().and_then(|path| {
                        path.ancestors()
                            .last()
                            .and_then(|root| Url::from_directory_path(root).ok())
                    });
                    self.action(Action::OpenRoot(url));
                    if matches!(self.mode, Mode::Browsing) {
                        self.root = filesystem_root;
                    }
                }
                None => self.error("Impossible de lire le dossier courant.".into()),
            }
        } else {
            self.input.insert(if source == Source::Github {
                "https://github.com/"
            } else {
                "https://"
            });
            self.mode = Mode::Url;
        }
    }
    pub fn toggle_filter(&mut self) {
        self.show_all = !self.show_all;
        self.apply_filter();
        self.load_descriptions();
    }
    pub fn edit_location(&mut self) {
        let source = self.current.as_ref().map_or(Source::Http, source_for);
        if source == Source::Local {
            self.select_source(Source::Http);
        } else {
            let current = self
                .current
                .as_ref()
                .map(location_label)
                .unwrap_or_default();
            self.select_source(source);
            self.input.clear();
            self.input.insert(&current);
        }
    }
    pub fn error(&mut self, message: String) {
        self.message = message;
        self.mode = Mode::Message;
    }
    pub fn select(&mut self) {
        if let Some(entry) = self
            .state
            .selected()
            .and_then(|i| self.entries.get(i))
            .cloned()
        {
            if entry.directory {
                self.action(Action::Open(entry.url));
            } else if is_script(&entry) {
                self.dialog_focus = 0;
                self.mode = Mode::Confirm(entry);
            } else {
                self.error("Ce fichier n’est pas un script .sh ou .ps1.".into());
            }
        }
    }
    pub fn parent(&mut self) {
        if let (Some(current), Some(root)) = (&self.current, &self.root) {
            if current != root {
                if let Ok(url) = current.join("../") {
                    if url.path().starts_with(root.path()) {
                        self.action(Action::Open(url));
                    }
                }
            }
        }
    }
    pub fn active_source(&self) -> Source {
        self.current.as_ref().map_or(Source::Local, source_for)
    }
    pub fn focus_sources(&mut self) {
        self.source_cursor = self.active_source();
        self.focus = Focus::Sources;
    }
    pub fn focus_contents(&mut self) {
        self.source_cursor = self.active_source();
        self.focus = Focus::Contents;
    }
    pub fn move_source(&mut self, delta: isize) {
        let index = SOURCES
            .iter()
            .position(|source| *source == self.source_cursor)
            .unwrap_or(0);
        let next = index.saturating_add_signed(delta).min(SOURCES.len() - 1);
        self.source_cursor = SOURCES[next];
    }
    pub fn choose_source(&mut self) {
        if self.current.is_some() && self.source_cursor == self.active_source() {
            self.focus_contents();
        } else {
            self.select_source(self.source_cursor);
        }
    }
    pub fn move_selection(&mut self, delta: isize) {
        if !self.entries.is_empty() {
            let old = self.state.selected().unwrap_or(0);
            let next = old.saturating_add_signed(delta).min(self.entries.len() - 1);
            self.state.select(Some(next));
        }
    }
}
