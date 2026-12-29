//! The interface as a user sees it: keys and clicks go in, the text on screen comes out.
use crate::{
    app::{Action, App, Dialog, Focus, Form, Overlay, StepResult, Tone},
    console::Outcome,
    journal::{Journal, ResultStatus},
    keys::{actions, buttons, Command, SAVE},
    location::{location_label, Source, SOURCES},
    mouse::Target,
    repository::{github_url, Entry, Tree},
    saved_sources::SavedSources,
    script::{Interpreters, Shell},
    session::draw_app,
    texts::{t, Problem, ENGLISH, SPOKEN},
    theme::{Glyphs, Theme},
    view::draw,
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::{
    backend::{Backend, TestBackend},
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier},
    Terminal,
};
use std::{
    io::{Read, Write},
    net::TcpListener,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};
use url::Url;

struct Screen {
    app: App,
    terminal: Terminal<TestBackend>,
}

impl Screen {
    fn new(width: u16, height: u16) -> Self {
        let mut app = App::new().unwrap();
        app.theme = Theme::from_variables(|_| None);
        app.interpreters = Interpreters {
            bash: Some(PathBuf::from("bash")),
            powershell: None,
        };
        Self {
            app,
            terminal: Terminal::new(TestBackend::new(width, height)).unwrap(),
        }
    }

    fn open(folder: &Path, width: u16, height: u16) -> Self {
        let mut screen = Self::new(width, height);
        let url = Url::from_directory_path(folder).unwrap();
        screen.app.request(Action::OpenRoot(url));
        screen
    }

    /// Draw, then return the rows as text.
    fn text(&mut self) -> String {
        self.terminal
            .draw(|frame| draw(frame, &mut self.app))
            .unwrap();
        let buffer = self.buffer();
        (0..buffer.area.height)
            .map(|y| row(buffer, Rect::new(0, y, buffer.area.width, 1)))
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn buffer(&self) -> &Buffer {
        self.terminal.backend().buffer()
    }

    /// Let the time pass that a person needs to read a question.
    fn settle(&mut self) {
        self.text();
        if let Some(asked) = self.app.overlays.last_mut().and_then(|o| o.asked.as_mut()) {
            *asked -= Duration::from_secs(1);
        }
    }

    /// Keys are pressed on a drawn screen, like in the real loop.
    fn press(&mut self, codes: &[KeyCode]) {
        for code in codes {
            self.settle();
            self.app.key(KeyEvent::new(*code, KeyModifiers::NONE));
        }
    }

    fn write(&mut self, text: &str) {
        for c in text.chars() {
            self.press(&[KeyCode::Char(c)]);
        }
    }

    fn zone(&mut self, target: &Target) -> Rect {
        let text = self.text();
        self.app
            .zones
            .find(target)
            .unwrap_or_else(|| panic!("{target:?} absent de l’écran :\n{text}"))
    }

    fn mouse(&mut self, kind: MouseEventKind, column: u16, row: u16) {
        self.app.mouse(MouseEvent {
            kind,
            column,
            row,
            modifiers: KeyModifiers::NONE,
        });
    }

    fn click(&mut self, target: Target) {
        self.settle();
        // The right end of a row is not covered by its check box.
        let area = self.zone(&target);
        let x = area.right() - 1;
        self.mouse(MouseEventKind::Down(MouseButton::Left), x, area.y);
        self.mouse(MouseEventKind::Up(MouseButton::Left), x, area.y);
    }

    fn click_button(&mut self, key: KeyCode) {
        let dialog = self.dialog().expect("un dialogue doit être ouvert");
        let index = buttons(&self.app, dialog)
            .iter()
            .position(|button| button.key == key)
            .unwrap_or_else(|| panic!("aucun bouton pour {key:?}"));
        self.click(Target::Button(index));
    }

    fn wait(&mut self, ready: impl Fn(&App) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !ready(&self.app) {
            assert!(
                Instant::now() < deadline,
                "délai dépassé :\n{}",
                self.text()
            );
            self.app.poll();
            thread::sleep(Duration::from_millis(2));
        }
    }

    fn loaded(&mut self) {
        self.wait(|app| app.loading.is_none());
    }

    fn names(&self) -> Vec<String> {
        self.app
            .rows
            .iter()
            .filter_map(|row| match row {
                crate::app::Row::Parent | crate::app::Row::SearchFurther => None,
                crate::app::Row::Entry(index) => Some(self.app.entries[*index].name.clone()),
            })
            .collect()
    }

    fn selected(&self) -> Vec<&str> {
        self.app
            .selection
            .iter()
            .map(|entry| entry.name.as_str())
            .collect()
    }

    fn dialog(&self) -> Option<&Dialog> {
        self.app.overlays.last().map(|overlay| &overlay.dialog)
    }

    fn button(&self) -> Option<usize> {
        self.app.overlays.last().and_then(|overlay| overlay.button)
    }

    fn address(&mut self) -> &mut Form {
        match self.app.overlays.last_mut() {
            Some(Overlay {
                dialog: Dialog::Address { form, .. },
                ..
            }) => form,
            _ => panic!("aucune adresse à l’écran"),
        }
    }

    /// The main loop, with a stand-in for the console.
    fn run(&mut self, mut console: impl FnMut(&str, &[u8]) -> Result<u32, Problem>) -> usize {
        let mut count = 0;
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            assert!(Instant::now() < deadline);
            self.app.poll();
            if let Some(run) = self.app.next_run() {
                count += 1;
                let outcome = console(&run.entry.name, &run.code.bytes).map(outcome);
                self.app.finish_run(run, outcome);
            } else if self.app.loading.is_none()
                && (self.app.series.is_none() || !self.app.overlays.is_empty())
            {
                return count;
            }
        }
    }
}

fn outcome(code: u32) -> Outcome {
    Outcome {
        code,
        duration: Duration::from_secs(2),
        output: format!("sortie {code}"),
        rerun: false,
    }
}

fn row(buffer: &Buffer, area: Rect) -> String {
    (area.x..area.right())
        .map(|x| buffer[(x, area.y)].symbol())
        .collect()
}

fn is_reversed(buffer: &Buffer, area: Rect) -> bool {
    buffer[(area.x, area.y)]
        .modifier
        .contains(Modifier::REVERSED)
}

fn folder(files: &[(&str, &str)]) -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap();
    for (name, contents) in files {
        match name.strip_suffix('/') {
            Some(name) => std::fs::create_dir(folder.path().join(name)).unwrap(),
            None => std::fs::write(folder.path().join(name), contents).unwrap(),
        }
    }
    folder
}

fn remote(url: &str) -> Entry {
    let url = Url::parse(url).unwrap();
    Entry {
        name: url.path().rsplit('/').next().unwrap().to_owned(),
        url,
        directory: false,
    }
}

/// Answer requests one by one, and return what was received.
fn serve(answers: Vec<(u16, &'static str)>) -> (String, thread::JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/", listener.local_addr().unwrap());
    let server = thread::spawn(move || {
        answers
            .into_iter()
            .map(|(status, body)| {
                let (mut stream, _) = listener.accept().unwrap();
                let mut request = [0; 2048];
                let length = stream.read(&mut request).unwrap();
                write!(
                    stream,
                    "HTTP/1.1 {status} Test\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len(),
                )
                .unwrap();
                String::from_utf8_lossy(&request[..length]).into_owned()
            })
            .collect()
    });
    (address, server)
}

use KeyCode::{BackTab, Backspace, Char, Delete, Down, End, Enter, Esc, Home, Left, PageDown};
use KeyCode::{PageUp, Right, Tab, Up};

// ---- Keyboard navigation ----------------------------------------------------------------------

#[test]
fn zones_are_reached_with_tab_and_their_items_with_arrows() {
    let folder = folder(&[("dossier/", ""), ("test.sh", "exit 0")]);
    let mut screen = Screen::open(folder.path(), 80, 24);
    let original = screen.app.current.clone();
    assert_eq!(screen.app.focus, Focus::List);
    screen.press(&[Tab]);
    assert_eq!(screen.app.focus, Focus::Actions);
    screen.press(&[Tab]);
    assert_eq!(screen.app.focus, Focus::Sources);
    assert_eq!(screen.app.focus_index, 0);
    screen.press(&[Right, Right]);
    assert_eq!(screen.app.focus_index, 2);
    assert_eq!(screen.app.current, original);
    assert!(screen.dialog().is_none());
    screen.press(&[Enter]);
    assert_eq!(screen.address().input.text, "https://github.com/");
    screen.press(&[Esc, Tab, Tab, Right, Char(' ')]);
    assert_eq!(screen.address().input.text, "https://");
    screen.press(&[Esc, Tab, Tab, Tab]);
    assert_eq!(screen.app.focus, Focus::Path);
    screen.press(&[Tab]);
    assert_eq!(screen.app.focus, Focus::Search);
    screen.press(&[Tab]);
    assert_eq!(screen.app.focus, Focus::List);
    screen.press(&[Tab, Tab, Right, Right, Right, Right]);
    assert_eq!(screen.app.focus_index, 3);
    screen.press(&[Enter]);
    assert!(matches!(screen.dialog(), Some(Dialog::SavedSources { .. })));
    screen.press(&[Esc]);
    screen.press(&[BackTab, BackTab, BackTab, Down]);
    assert_eq!(screen.app.focus, Focus::List);
    assert_eq!(screen.app.current, original);
}

#[test]
fn arrows_open_and_leave_folders_and_stop_at_the_ends_of_the_list() {
    let folder = folder(&[("dossier/", ""), ("test.sh", "exit 0")]);
    std::fs::write(folder.path().join("dossier/interne.sh"), "exit 0").unwrap();
    let mut screen = Screen::open(folder.path(), 80, 24);
    let original = screen.app.current.clone();
    screen.press(&[Down, Down, Down]);
    assert_eq!(screen.app.highlighted().unwrap().name, "test.sh");
    screen.press(&[Home]);
    assert!(screen.text().contains("◂ ..   Dossier parent"));
    assert!(screen.app.highlighted().is_none());
    screen.press(&[Up, Down, Right]);
    assert_eq!(screen.names(), ["interne.sh"]);
    // The folder just left is highlighted again.
    screen.press(&[Left]);
    assert_eq!(screen.app.current, original);
    assert_eq!(screen.app.highlighted().unwrap().name, "dossier");
    // The parent row does the same as ←, and goes above the opened folder.
    screen.press(&[Home, Enter]);
    assert_eq!(
        screen.app.current.as_ref().unwrap().to_file_path().unwrap(),
        folder.path().parent().unwrap()
    );
}

#[test]
fn pages_and_ends_cover_a_long_list() {
    let folder = tempfile::tempdir().unwrap();
    for index in 0..60 {
        std::fs::write(folder.path().join(format!("script-{index:02}.sh")), "").unwrap();
    }
    let mut screen = Screen::open(folder.path(), 80, 24);
    assert!(screen.text().contains(" 1/60"));
    let page = screen.app.page;
    assert!(page >= 17, "{page} lignes de liste seulement");
    screen.press(&[PageDown]);
    assert!(screen.text().contains(&format!(" {}/60", page)));
    screen.press(&[End]);
    let text = screen.text();
    assert!(text.contains(" 60/60") && text.contains("script-59.sh"));
    assert!(!text.contains("script-00.sh"));
    screen.press(&[PageUp, Char('g')]);
    assert_eq!(screen.app.cursor, 0);
    screen.press(&[Char('G')]);
    assert_eq!(screen.app.highlighted().unwrap().name, "script-59.sh");
}

#[test]
fn empty_folder_says_so_and_keeps_every_zone_reachable() {
    let folder = folder(&[("vide/", "")]);
    let mut screen = Screen::open(&folder.path().join("vide"), 80, 24);
    assert!(screen.text().contains("Ce dossier est vide."));
    screen.press(&[Down, PageDown, End, Char(' '), Char('x')]);
    assert!(screen.dialog().is_none());
    screen.press(&[Tab, Tab]);
    assert_eq!(screen.app.focus, Focus::Sources);
    screen.press(&[Esc, Left]);
    assert_eq!(screen.names(), ["vide"]);
}

#[test]
fn escape_goes_back_and_never_quits() {
    let folder = folder(&[("dossier/", ""), ("test.sh", "")]);
    let mut screen = Screen::open(folder.path(), 80, 24);
    let original = screen.app.current.clone();
    screen.press(&[Enter]);
    assert_ne!(screen.app.current, original);
    screen.press(&[Esc]);
    assert_eq!(screen.app.current, original);
    screen.press(&[Esc]);
    assert!(screen.text().contains("Échap ne quitte pas"));
    assert_eq!(screen.app.current, original);
    assert!(!screen.app.quit);
    screen.press(&[Char('q')]);
    assert!(screen.app.quit);
}

#[test]
fn quitting_asks_first_when_scripts_are_checked() {
    let folder = folder(&[("test.sh", "")]);
    let mut screen = Screen::open(folder.path(), 80, 24);
    screen.press(&[Char(' '), Char('q')]);
    assert!(screen.text().contains("1 script est coché"));
    screen.press(&[Enter]);
    assert!(screen.dialog().is_none() && !screen.app.quit);
    screen.press(&[Char('q'), Char('q')]);
    assert!(screen.app.quit);
    let mut screen = Screen::open(folder.path(), 80, 24);
    screen.press(&[Char(' ')]);
    screen
        .app
        .key(KeyEvent::new(Char('c'), KeyModifiers::CONTROL));
    assert!(screen.app.quit);
}

#[test]
fn help_lists_every_shortcut_of_the_action_bar() {
    let folder = folder(&[("test.sh", "")]);
    let mut screen = Screen::open(folder.path(), 120, 60);
    screen.press(&[Char('?')]);
    let text = screen.text();
    for label in ["Chercher dans le dossier", "Pg↑ Pg↓", "Espace", "Ctrl+C"] {
        assert!(text.contains(label), "{label} absent :\n{text}");
    }
    screen.press(&[Char('?')]);
    assert!(screen.dialog().is_none());
    let help = crate::keys::command_line_help();
    assert!(help.contains("Usage") && help.contains("NO_COLOR") && help.contains("Espace"));
}

// ---- Search and filter ------------------------------------------------------------------------

#[test]
fn search_filters_while_typing_and_opens_the_best_match() {
    let folder = folder(&[
        ("client-wireguard.sh", "echo client"),
        ("wireguard.sh", "echo serveur"),
        ("wiki.sh", ""),
        ("dossier/", ""),
    ]);
    let mut screen = Screen::open(folder.path(), 80, 24);
    screen.press(&[Char('/')]);
    screen.write("WIRE");
    // Names that start with the search come first.
    assert_eq!(screen.names(), ["wireguard.sh", "client-wireguard.sh"]);
    assert!(screen.text().contains("2 résultats"));
    screen.write("guard cl");
    assert_eq!(screen.names(), ["client-wireguard.sh"]);
    screen.press(&[Backspace, Backspace, Backspace, Enter]);
    assert!(screen.text().contains("echo serveur"));
    screen.press(&[Esc]);
    assert_eq!(screen.names().len(), 2);
    // The highlighted result stays highlighted in the whole list.
    screen.press(&[Esc]);
    assert_eq!(screen.names().len(), 4);
    assert_eq!(screen.app.highlighted().unwrap().name, "wireguard.sh");
    assert_eq!(screen.app.focus, Focus::List);
}

#[test]
fn search_keeps_letters_for_itself_and_explains_an_empty_result() {
    let folder = folder(&[("a.sh", ""), ("b.sh", "")]);
    let mut screen = Screen::open(folder.path(), 80, 24);
    screen.press(&[Char(' '), Char('/')]);
    screen.write("q x");
    assert!(!screen.app.quit && screen.dialog().is_none());
    assert!(screen.text().contains("Aucun nom ne contient « q x »"));
    // Without any result, Enter looks further and never opens something else.
    screen.press(&[Enter]);
    screen.loaded();
    screen.press(&[Enter, Down]);
    assert!(screen.dialog().is_none() && screen.app.loading.is_none());
    let text = screen.text();
    assert!(
        text.contains("Aucun nom ne contient « q x » dans les sous-dossiers."),
        "{text}"
    );
    screen.press(&[Esc]);
    assert_eq!(screen.names(), ["a.sh", "b.sh"]);
    assert_eq!(screen.selected(), ["a.sh"]);
    // Results can be checked without losing the search.
    screen.press(&[Char('/')]);
    screen.write("b");
    screen.press(&[Tab, Char(' ')]);
    assert_eq!(screen.selected(), ["a.sh", "b.sh"]);
    assert_eq!(screen.names(), ["b.sh"]);
}

/// `sub/deep/wireguard.sh` with its description, beside names that only look like it.
fn nested_folder() -> tempfile::TempDir {
    let folder = folder(&[("a.sh", ""), ("sub/", ""), ("sub/deep/", "")]);
    for (path, contents) in [
        ("sub/deep/wireguard.sh", "echo serveur"),
        ("sub/deep/wireguard.txt", "Installe le serveur."),
        ("sub/deep/wiki.md", ""),
        ("sub/wireguard.txt", "Autre dossier."),
    ] {
        std::fs::write(folder.path().join(path), contents).unwrap();
    }
    folder
}

#[test]
fn a_search_can_go_on_below_the_folder() {
    let folder = nested_folder();
    let mut screen = Screen::open(folder.path(), 80, 24);
    screen.press(&[Char('/')]);
    screen.write("wireguard");
    assert!(screen.names().is_empty());
    let text = screen.text();
    assert!(
        text.contains("Aucun nom ne contient « wireguard » dans ce dossier.")
            && text.contains("Chercher « wireguard » dans les sous-dossiers"),
        "{text}"
    );
    screen.press(&[Enter]);
    screen.loaded();
    assert_eq!(screen.names(), ["wireguard.sh"]);
    let text = screen.text();
    assert!(
        text.contains("sub/deep/wireguard.sh")
            && text.contains("1 résultat dans les sous-dossiers"),
        "{text}"
    );
    // A result is read, checked and described like in its own folder.
    screen.press(&[Enter]);
    screen.wait(|app| {
        app.highlighted()
            .is_some_and(|entry| app.description(entry) == Some("Installe le serveur."))
    });
    screen.app.update_sheet();
    let text = screen.text();
    assert!(
        text.contains("echo serveur") && text.contains("Installe le serveur."),
        "{text}"
    );
    screen.press(&[Esc, Tab, Char(' ')]);
    assert_eq!(screen.selected(), ["wireguard.sh"]);
    // Leaving the search gives the folder back.
    screen.press(&[Esc]);
    assert_eq!(screen.names(), ["sub", "a.sh"]);
    assert_eq!(screen.selected(), ["wireguard.sh"]);
}

#[test]
fn a_wide_search_reads_paths_but_lists_only_what_is_named() {
    let folder = nested_folder();
    let mut screen = Screen::open(folder.path(), 80, 24);
    screen.press(&[Char('/')]);
    screen.write("deep");
    screen.press(&[Enter]);
    screen.loaded();
    // Not everything the folder holds, only what bears the name.
    assert_eq!(screen.names(), ["deep"]);
    // A folder is found as it is written on screen.
    screen.write("/");
    assert_eq!(screen.names(), ["deep"]);
    screen.write("wire");
    assert_eq!(screen.names(), ["wireguard.sh"]);
    for _ in 0.."deep/wire".len() {
        screen.press(&[Backspace]);
    }
    assert_eq!(screen.names(), ["sub", "a.sh"]);
    screen.write("sub wire");
    assert!(screen.names().is_empty());
    screen.press(&[Enter]);
    screen.loaded();
    assert_eq!(screen.names(), ["wireguard.sh"]);
    // Opening a folder found this way leaves the search.
    for _ in 0..5 {
        screen.press(&[Backspace]);
    }
    assert_eq!(screen.names(), ["sub"]);
    screen.press(&[Enter]);
    assert_eq!(screen.names(), ["deep"]);
    assert!(screen.app.query.text.is_empty());
}

#[test]
fn a_wide_search_is_offered_below_results_and_can_be_left_at_any_time() {
    let folder = nested_folder();
    std::fs::write(folder.path().join("a.txt"), "Le premier.").unwrap();
    let mut screen = Screen::open(folder.path(), 100, 24);
    let summary = |app: &App| {
        let entry = app.entries.iter().find(|entry| entry.name == "a.sh");
        entry.and_then(|entry| app.summary(entry).map(str::to_owned))
    };
    screen.wait(|app| summary(app).is_some());
    // The letters typed while it loads are lost, but `q` is one of them.
    screen.press(&[Char('/')]);
    screen.write("s");
    screen.press(&[Enter, Esc, Char('/')]);
    screen.write("a.sh");
    screen.press(&[Tab, End, Enter, Char('/')]);
    screen.loaded();
    assert_eq!(screen.names(), ["a.sh"]);
    assert!(screen.app.wide.is_some());
    screen.press(&[Esc, Char('/')]);
    screen.write("wireguard");
    screen.press(&[Enter, Char('q')]);
    assert!(!screen.app.quit && screen.dialog().is_none());
    screen.press(&[Esc]);
    assert!(screen.app.loading.is_none() && screen.app.wide.is_none());
    assert_eq!(screen.app.query.text, "wireguard");
    screen.press(&[Enter]);
    screen.loaded();
    assert_eq!(screen.names(), ["wireguard.sh"]);
    // The page beside the list gives the description too.
    screen.text();
    screen.wait(|app| app.highlighted().is_some_and(|e| app.summary(e).is_some()));
    // Other files appear with the filter off, and the folder keeps its descriptions.
    screen.press(&[Tab, Char('t')]);
    assert_eq!(
        screen.names(),
        ["wireguard.txt", "wireguard.sh", "wireguard.txt"]
    );
    screen.press(&[Esc]);
    screen.wait(|app| summary(app).as_deref() == Some("Le premier."));
    screen.press(&[Char('t')]);
    assert_eq!(screen.names(), ["sub", "a.sh"]);
    // Refreshing leaves the search and reads the folder again.
    screen.press(&[Char('/')]);
    screen.write("wireguard");
    screen.press(&[Enter]);
    screen.loaded();
    std::fs::write(folder.path().join("b.sh"), "").unwrap();
    screen.press(&[Tab, Char('r')]);
    assert_eq!(screen.names(), ["sub", "a.sh", "b.sh"]);
}

#[test]
fn the_title_of_a_file_index_is_not_a_path() {
    let index = "<a href=\"restore.sh\">Backup / restore.sh</a><a href=\"b.sh\">b / .b.sh</a>";
    let (address, server) = serve(vec![(200, index)]);
    let mut screen = Screen::new(80, 24);
    screen.app.start(Some(&address));
    screen.loaded();
    server.join().unwrap();
    screen.press(&[Char('/')]);
    screen.write("backup");
    assert_eq!(screen.names(), ["Backup / restore.sh"]);
}

#[test]
fn apache_truncated_names_can_be_searched_by_their_full_filename() {
    let index = concat!(
        r#"<a href="Sauvegarder%20les%20%C3%A9tats%20locaux.sh">Sauvegarder les �..&gt;</a>"#,
        r#"<a href="autre.sh">Libellé court..&gt;</a>"#,
    );
    let (address, server) = serve(vec![(200, index)]);
    let mut screen = Screen::new(80, 24);
    screen.app.start(Some(&address));
    screen.loaded();
    server.join().unwrap();
    assert_eq!(
        screen.names(),
        ["Libellé court..>", "Sauvegarder les états locaux.sh"]
    );
    screen.press(&[Char('/')]);
    screen.write("locaux.sh");
    assert_eq!(screen.names(), ["Sauvegarder les états locaux.sh"]);
}

#[test]
fn a_wide_search_covers_a_whole_github_repository_but_no_file_index() {
    let root = github_url("https://github.com/equipe/outils").unwrap();
    let entry = |path: &str, directory| Entry {
        name: path
            .trim_end_matches('/')
            .rsplit('/')
            .next()
            .unwrap()
            .into(),
        url: root.join(path).unwrap(),
        directory,
    };
    let mut screen = Screen::new(80, 24);
    screen
        .app
        .listings
        .insert(root.clone(), vec![entry("ct/", true), entry("vm/", true)]);
    screen.app.listings.insert(
        root.join("vm/").unwrap(),
        vec![entry("vm/debian.sh", false)],
    );
    screen.app.trees.insert(
        root.clone(),
        Tree {
            entries: vec![entry("ct/", true), entry("ct/wireguard.sh", false)],
            paths: vec!["ct".into(), "ct/wireguard.sh".into()],
            complete: false,
        },
    );
    screen.app.request(Action::OpenRoot(root.clone()));
    screen.app.request(Action::Open(root.join("vm/").unwrap()));
    screen.press(&[Char('/')]);
    screen.write("wire");
    assert!(screen
        .text()
        .contains("Chercher « wire » dans tout le dépôt"));
    screen.press(&[Enter]);
    assert_eq!(screen.names(), ["wireguard.sh"]);
    let text = screen.text();
    assert!(
        text.contains("ct/wireguard.sh")
            && text.contains("1 résultat dans tout le dépôt")
            && text.contains("recherche incomplète"),
        "{text}"
    );

    let (address, server) = serve(vec![(200, "<a href=\"a.sh\">a.sh</a>")]);
    let mut screen = Screen::new(80, 24);
    screen.app.start(Some(&address));
    screen.loaded();
    server.join().unwrap();
    screen.press(&[Char('/')]);
    screen.write("wire");
    let text = screen.text();
    assert!(!text.contains("Chercher « wire »"), "{text}");
}

#[test]
fn filter_counts_what_it_hides_and_descriptions_are_shown() {
    let folder = folder(&[
        ("alpha.sh", "echo ok"),
        ("alpha.txt", "Résumé\nUne ligne\nFin"),
        ("windows.ps1", ""),
        (".htaccess", "private"),
        (".htpasswd", "private"),
        ("autre.md", "note"),
    ]);
    let mut screen = Screen::open(folder.path(), 80, 24);
    assert_eq!(screen.names(), ["alpha.sh"]);
    assert!(screen
        .text()
        .contains("1 script masqué (PowerShell absent), 1 autre"));
    let alpha = screen.app.highlighted().unwrap().clone();
    screen.wait(|app| app.summary(&alpha) == Some("Résumé"));
    assert!(screen.text().contains("alpha.sh   Résumé"));
    screen.press(&[Enter]);
    let text = screen.text();
    assert!(text.contains("Une ligne") && text.contains("echo ok"));
    screen.press(&[Esc]);

    screen.click(Target::Command(Command::Run));
    screen.press(&[Esc, Char('t')]);
    let names = screen.names();
    for name in ["alpha.txt", "windows.ps1", "autre.md"] {
        assert!(names.iter().any(|known| known == name), "{name} absent");
    }
    assert!(!names.iter().any(|name| name.starts_with(".ht")));
    assert!(!screen.text().contains("masqué"));
    // Any file can be read, only supported scripts can be run.
    for (name, executable) in [
        ("autre.md", false),
        ("windows.ps1", false),
        ("alpha.sh", true),
    ] {
        while screen
            .app
            .highlighted()
            .is_none_or(|entry| entry.name != name)
        {
            let before = screen.app.cursor;
            screen.press(&[Down]);
            if screen.app.cursor == before {
                screen.press(&[Home]);
            }
        }
        screen.press(&[Enter]);
        assert_eq!(screen.text().contains("x Exécuter"), executable, "{name}");
        screen.press(&[Char('x')]);
        assert_eq!(screen.app.next_run().is_some(), executable, "{name}");
        if !executable {
            screen.press(&[Esc]);
        }
    }
    screen.press(&[Char('t')]);
    assert_eq!(screen.names(), ["alpha.sh"]);
}

#[test]
fn every_command_of_the_action_bar_works_without_its_shortcut() {
    let folder = folder(&[("notes.md", ""), ("test.sh", "")]);
    let mut screen = Screen::open(folder.path(), 140, 34);
    screen.press(&[Tab]);
    let shown = screen.app.zones.actions();
    assert_eq!(shown.len(), actions(&screen.app).len());
    let filter = shown.iter().position(|c| *c == Command::Filter).unwrap();
    for _ in 0..filter {
        screen.press(&[Right]);
    }
    let area = screen.zone(&Target::Command(Command::Filter));
    assert!(is_reversed(screen.buffer(), area));
    screen.press(&[Enter]);
    assert!(screen.app.show_all);
    assert!(screen.text().contains("t Compatibles"));
    screen.click(Target::Command(Command::Filter));
    assert!(!screen.app.show_all);
}

// ---- Layout -----------------------------------------------------------------------------------

#[test]
fn focus_is_distinct_from_the_active_source() {
    let folder = folder(&[("test.sh", "exit 0")]);
    let mut screen = Screen::open(folder.path(), 80, 24);
    screen.press(&[Tab, Tab]);
    let local = screen.zone(&Target::Source(Source::Local));
    let http = screen.zone(&Target::Source(Source::Http));
    assert!(is_reversed(screen.buffer(), local));
    screen.press(&[Right]);
    screen.text();
    let buffer = screen.buffer();
    assert!(is_reversed(buffer, http) && !is_reversed(buffer, local));
    assert!(buffer[(local.right() - 1, local.y)]
        .modifier
        .contains(Modifier::UNDERLINED));
    screen.press(&[Down]);
    screen.text();
    assert!(!is_reversed(screen.buffer(), http));
}

#[test]
fn sources_and_essential_actions_stay_clickable_at_each_width() {
    let folder = folder(&[("test.sh", "")]);
    for width in [24, 28, 32, 54, 80, 120] {
        for source in SOURCES {
            let mut screen = Screen::open(folder.path(), width, 24);
            let area = screen.zone(&Target::Source(source));
            let label = row(screen.buffer(), area);
            assert!(label.contains((t().source)(source)), "{width} : {label}");
            screen.click(Target::Source(source));
            match source {
                Source::Local => assert!(screen.dialog().is_none()),
                _ => assert!(matches!(
                    screen.dialog(),
                    Some(Dialog::Address { source: shown, .. }) if *shown == source
                )),
            }
        }
        let mut screen = Screen::open(folder.path(), width, 24);
        screen.click(Target::SavedSources);
        assert!(matches!(screen.dialog(), Some(Dialog::SavedSources { .. })));
        screen.press(&[Esc]);
        screen.click(Target::Command(Command::Open));
        assert!(matches!(screen.dialog(), Some(Dialog::Script(_))));
        screen.press(&[Esc]);
        screen.click(Target::Command(Command::Quit));
        assert!(screen.app.quit);
    }
}

#[test]
fn side_panel_shows_the_code_and_the_order_when_there_is_room() {
    let folder = folder(&[("premier.sh", "echo un"), ("second.sh", "echo deux")]);
    let mut screen = Screen::open(folder.path(), 110, 30);
    screen.press(&[Char(' '), Down, Char(' ')]);
    let text = screen.text();
    assert!(text.contains("│ second.sh") && text.contains("echo deux"));
    assert!(text.contains("2 cochés"));
    assert!(text.contains("  1 premier.sh") && text.contains("  2 second.sh"));
    let mut narrow = Screen::open(folder.path(), 80, 24);
    narrow.press(&[Char(' '), Down, Char(' ')]);
    let text = narrow.text();
    assert!(!text.contains("echo deux"));
    assert!(text.contains("2 cochés   1 premier.sh  2 second.sh"));
}

#[test]
fn colors_are_the_named_ones_and_disappear_on_request() {
    let folder = folder(&[("dossier/", ""), ("test.sh", "echo \"ok\" # fin")]);
    let mut screen = Screen::open(folder.path(), 120, 30);
    screen.press(&[Down, Char(' ')]);
    screen.text();
    let named = |color: Color| !matches!(color, Color::Rgb(..) | Color::Indexed(_));
    let cells = &screen.buffer().content;
    assert!(cells
        .iter()
        .all(|cell| named(cell.fg) && cell.bg == Color::Reset));
    assert!(cells.iter().any(|cell| cell.fg != Color::Reset));

    screen.app.theme.color = false;
    for dialog in [None, Some(Char('x')), Some(Char('?')), Some(Char('3'))] {
        screen.press(&dialog.into_iter().collect::<Vec<_>>());
        screen.text();
        assert!(screen
            .buffer()
            .content
            .iter()
            .all(|cell| cell.fg == Color::Reset && cell.bg == Color::Reset));
        if dialog.is_some() {
            screen.press(&[Esc]);
        }
    }
    // What is highlighted remains visible without any color.
    let row = screen.zone(&Target::Row(screen.app.cursor));
    assert!(is_reversed(screen.buffer(), row));
}

#[test]
fn named_palettes_color_folder_glyphs_without_painting_the_background() {
    let folder = folder(&[("dossier/", ""), ("test.sh", "echo ok")]);
    let mut screen = Screen::open(folder.path(), 80, 24);
    screen.press(&[Down]);
    for (name, accent) in [
        ("default", Color::Cyan),
        ("blue", Color::LightBlue),
        ("amber", Color::Yellow),
        ("unknown", Color::Cyan),
    ] {
        screen.app.theme =
            Theme::from_variables(|key| (key == "MYEASYTOOLKIT_THEME").then(|| name.into()));
        screen.text();
        let cells = &screen.buffer().content;
        assert!(cells
            .iter()
            .any(|cell| cell.symbol() == "▸" && cell.fg == accent));
        assert!(cells.iter().all(|cell| cell.bg == Color::Reset
            && !matches!(cell.fg, Color::Rgb(..) | Color::Indexed(_))));
    }
}

#[test]
fn glyphs_can_be_replaced_down_to_plain_ascii() {
    let folder = folder(&[("dossier/", ""), ("test.sh", "echo ok")]);
    let mut screen = Screen::open(folder.path(), 110, 24);
    assert!(screen.text().contains("▸ dossier/"));
    screen.press(&[Char('i')]);
    assert!(screen.text().contains("📁"));
    screen.press(&[Char('i')]);
    let text = screen.text();
    assert!(text.contains("+ dossier/"));
    for symbol in ["▸", "◂", "│", "─", "┬", "█", "›"] {
        assert!(!text.contains(symbol), "{symbol} reste affiché");
    }
    screen.press(&[Char('i')]);
    assert!(screen.text().contains("▸ dossier/"));
}

#[test]
fn nerd_font_is_opt_in_and_keeps_folders_and_scripts_aligned() {
    let folder = folder(&[("dossier/", ""), ("test.sh", "echo ok")]);
    let mut screen = Screen::open(folder.path(), 40, 12);
    screen.app.theme =
        Theme::from_variables(|key| (key == "MYEASYTOOLKIT_GLYPHS").then(|| "nerd".into()));
    assert_eq!(screen.app.theme.glyphs, Glyphs::Nerd);
    let text = screen.text();
    assert!(text.contains("\u{f07b} dossier/"));
    assert!(text.contains("\u{f120} test.sh"));
    let folder = screen.zone(&Target::Row(screen.app.cursor));
    let script = screen.zone(&Target::Row(screen.app.cursor + 1));
    let start = (folder.x..folder.right())
        .find(|x| screen.buffer()[(*x, folder.y)].symbol() == "d")
        .unwrap();
    assert_eq!(screen.buffer()[(start, script.y)].symbol(), "t");
    for glyphs in [Glyphs::Symbols, Glyphs::Emoji, Glyphs::Ascii, Glyphs::Nerd] {
        screen.press(&[Char('i')]);
        assert_eq!(screen.app.theme.glyphs, glyphs);
    }
}

#[test]
fn compact_layout_gives_the_list_more_space_and_keeps_reading_reachable() {
    let folder = tempfile::tempdir().unwrap();
    for number in 0..30 {
        std::fs::write(
            folder.path().join(format!("script-{number:02}.sh")),
            "echo ok",
        )
        .unwrap();
    }
    for (width, height, normal_rows, normal_width) in [(120, 24, 18, 63), (40, 12, 6, 38)] {
        let mut screen = Screen::open(folder.path(), width, height);
        let target = Target::Row(screen.app.cursor);
        assert_eq!(screen.zone(&target).width, normal_width);
        assert_eq!(screen.app.page, normal_rows);
        assert_eq!(
            screen.app.zones.find(&Target::Preview).is_some(),
            width >= 100
        );
        screen.press(&[Char('m')]);
        assert_eq!(screen.zone(&target).width, width - 2);
        assert_eq!(screen.app.page, normal_rows + 1);
        assert!(screen.app.zones.find(&Target::Preview).is_none());
        screen.click(target);
        assert!(matches!(screen.dialog(), Some(Dialog::Script(_))));
        assert!(screen.text().contains("echo ok"));
        screen.press(&[Enter]);
        assert!(screen.dialog().is_none());
        assert!(screen.app.next_run().is_none());
        screen.press(&[Enter]);
        assert!(matches!(screen.dialog(), Some(Dialog::Script(_))));
        assert!(screen.app.next_run().is_none());
    }
}

#[test]
fn compact_mode_can_be_switched_by_mouse_when_the_action_bar_has_room() {
    let folder = folder(&[("test.sh", "echo ok")]);
    let mut screen = Screen::open(folder.path(), 140, 24);
    screen.click(Target::Command(Command::Compact));
    assert!(screen.app.theme.compact);
    let action = screen.zone(&Target::Command(Command::Compact));
    assert!(screen.buffer()[(action.right() - 1, action.y)]
        .modifier
        .contains(Modifier::UNDERLINED));
    screen.click(Target::Command(Command::Compact));
    assert!(!screen.app.theme.compact);
}

#[test]
fn every_screen_fits_the_smallest_terminals() {
    let folder = folder(&[("dossier/", ""), ("test.sh", "echo ok")]);
    for (width, height) in [
        (80, 24),
        (40, 10),
        (32, 12),
        (24, 6),
        (8, 4),
        (3, 2),
        (1, 1),
    ] {
        let mut screen = Screen::open(folder.path(), width, height);
        screen.press(&[Down, Char(' ')]);
        for opening in ['x', '?', '2', 'q', '/', 'f'] {
            screen.press(&[Char(opening)]);
            screen.text();
            screen.press(&[Esc]);
        }
        screen.app.push(Dialog::Password {
            action: Action::OpenRoot(Url::parse("https://example.com/").unwrap()),
            username: "alice".into(),
            form: Form::default(),
        });
        screen.write("secret");
        let text = screen.text();
        assert!(!text.contains("secret") && !text.contains("alice"));
    }
}

// ---- Mouse ------------------------------------------------------------------------------------

#[test]
fn a_click_highlights_and_a_second_one_opens() {
    let folder = folder(&[("dossier/", ""), ("a.sh", "echo a"), ("b.sh", "echo b")]);
    let mut screen = Screen::open(folder.path(), 80, 24);
    // Rows: "..", the folder, then the scripts.
    screen.click(Target::Row(3));
    assert_eq!(screen.app.highlighted().unwrap().name, "b.sh");
    assert!(screen.dialog().is_none());
    screen.click(Target::Row(3));
    assert!(screen.text().contains("echo b"));
    screen.click(Target::Button(0));
    assert!(screen.dialog().is_none());
    screen.click(Target::Row(1));
    screen.click(Target::Row(1));
    assert!(screen
        .app
        .current
        .as_ref()
        .unwrap()
        .path()
        .ends_with("/dossier/"));
    let home = Url::from_directory_path(folder.path()).unwrap();
    screen.click(Target::Crumb(home.clone()));
    assert_eq!(screen.app.current, Some(home));
}

#[test]
fn boxes_order_the_selection_across_folders() {
    let folder = folder(&[("sub/", ""), ("a.sh", ""), ("b.sh", ""), ("other.txt", "")]);
    std::fs::write(folder.path().join("sub/c.ps1"), "").unwrap();
    let mut screen = Screen::open(folder.path(), 100, 24);
    screen.click(Target::Check(3));
    screen.press(&[Up, Char(' ')]);
    assert_eq!(screen.selected(), ["b.sh", "a.sh"]);
    screen.press(&[Char(' '), Char(' ')]);
    assert_eq!(screen.selected(), ["b.sh", "a.sh"]);
    let text = screen.text();
    assert!(text.contains("[2] $ a.sh") && text.contains("[1] $ b.sh"));
    screen.press(&[Up, Enter, Char('t'), Down, Char(' '), Left]);
    assert_eq!(screen.selected(), ["b.sh", "a.sh", "c.ps1"]);
    // Removing the first one renumbers the others.
    screen.click(Target::Check(3));
    assert!(screen.text().contains("[1] $ a.sh"));

    screen.click(Target::Command(Command::Clear));
    assert!(screen.app.selection.is_empty());
    assert!(screen.text().contains("c pour rétablir"));
    screen.press(&[Char('c')]);
    assert_eq!(screen.selected(), ["a.sh", "c.ps1"]);
}

#[test]
fn wheel_and_scrollbar_move_the_list_without_losing_the_highlight() {
    let folder = tempfile::tempdir().unwrap();
    for index in 0..60 {
        std::fs::write(folder.path().join(format!("script-{index:02}.sh")), "").unwrap();
    }
    let mut screen = Screen::open(folder.path(), 80, 24);
    let bar = screen.zone(&Target::Scrollbar);
    screen.mouse(MouseEventKind::ScrollDown, 10, 10);
    assert_eq!(screen.app.offset, 3);
    assert_eq!(screen.app.cursor, 3);
    screen.mouse(MouseEventKind::Down(MouseButton::Left), bar.x, bar.y);
    assert_eq!(screen.app.offset, 0);
    screen.mouse(
        MouseEventKind::Drag(MouseButton::Left),
        bar.x - 20,
        bar.bottom() + 5,
    );
    assert!(screen.text().contains("script-59.sh"));
    screen.mouse(MouseEventKind::Up(MouseButton::Left), bar.x, bar.y);
    screen.mouse(MouseEventKind::Drag(MouseButton::Left), bar.x, bar.y);
    assert!(screen.text().contains("script-59.sh"));
    screen.mouse(MouseEventKind::ScrollUp, 10, 10);
    assert!(!screen.text().contains("script-59.sh"));
}

#[test]
fn the_list_cannot_be_clicked_through_a_dialog() {
    let folder = folder(&[("a.sh", ""), ("b.sh", "")]);
    let mut screen = Screen::open(folder.path(), 80, 24);
    let check = screen.zone(&Target::Check(1));
    let source = screen.zone(&Target::Source(Source::Github));
    screen.press(&[Char('2')]);
    screen.text();
    screen.mouse(MouseEventKind::Down(MouseButton::Left), check.x, check.y);
    screen.mouse(MouseEventKind::Down(MouseButton::Left), source.x, source.y);
    assert!(screen.app.selection.is_empty());
    assert!(matches!(
        screen.dialog(),
        Some(Dialog::Address {
            source: Source::Http,
            ..
        })
    ));
}

// ---- Addresses and network --------------------------------------------------------------------

#[test]
fn saved_sources_can_be_reopened_and_edited_with_keys_and_clicks() {
    let profile = tempfile::tempdir().unwrap();
    let config = profile.path().join("config");
    let first = folder(&[("favorite/", "")]);
    let second = folder(&[("current.sh", "echo ok")]);
    let first_url = Url::from_directory_path(first.path()).unwrap();
    let favorite = first_url.join("favorite/").unwrap();
    let second_url = Url::from_directory_path(second.path()).unwrap();

    let mut screen = Screen::new(40, 12);
    screen.app.saved_sources = SavedSources::load(config.clone()).unwrap();
    screen.app.request(Action::OpenRoot(first_url.clone()));
    screen.app.request(Action::Open(favorite.clone()));
    assert_eq!(screen.app.saved_sources.recent(), [first_url]);
    screen.press(&[Char('f'), Char('a'), Esc]);
    screen.app.request(Action::OpenRoot(second_url.clone()));
    drop(screen);

    let mut restarted = Screen::new(40, 12);
    restarted.app.saved_sources = SavedSources::load(config.clone()).unwrap();
    restarted.app.start(None);
    assert_eq!(restarted.app.current.as_ref(), Some(&second_url));
    restarted.click(Target::SavedSources);
    assert!(restarted.text().contains("Favoris et sources récentes"));
    restarted.click(Target::DialogRow(0));
    assert_eq!(restarted.app.current.as_ref(), Some(&favorite));
    assert!(restarted.dialog().is_none());
    assert!(restarted.app.next_run().is_none());

    restarted.press(&[Char('f')]);
    restarted.click(Target::Button(2));
    let saved = SavedSources::load(config).unwrap();
    assert_eq!(saved.rows().next(), Some((false, &favorite)));
    assert!(saved.recent().contains(&second_url));
    restarted.press(&[Down, Enter]);
    assert_eq!(restarted.app.current.as_ref(), Some(&second_url));
}

#[test]
fn a_saved_github_subfolder_reopens_with_its_branch_after_restart() {
    let profile = tempfile::tempdir().unwrap();
    let config = profile.path().join("config");
    let page = "https://github.com/equipe/outils/tree/feature%2Fnetwork/infra/tools/";
    let folder = github_url(page).unwrap();
    let mut screen = Screen::new(80, 24);
    screen.app.saved_sources = SavedSources::load(config.clone()).unwrap();
    screen.app.listings.insert(folder.clone(), Vec::new());
    screen.app.request(Action::OpenRoot(folder.clone()));
    screen.press(&[Char('f'), Char('a')]);

    let saved = SavedSources::load(config).unwrap();
    assert_eq!(saved.rows().next(), Some((true, &folder)));
    let mut restarted = Screen::new(80, 24);
    restarted.app.saved_sources = saved;
    restarted.app.listings.insert(folder.clone(), Vec::new());
    restarted.app.start(None);
    assert!(restarted.app.loading.is_none());
    assert_eq!(restarted.app.current.as_ref(), Some(&folder));
    restarted.press(&[Char('3')]);
    assert_eq!(restarted.address().input.text, page);
}

#[test]
fn the_explicit_address_has_priority_and_a_failed_open_is_not_recorded() {
    let profile = tempfile::tempdir().unwrap();
    let first = Url::from_directory_path(profile.path()).unwrap();
    let config = profile.path().join("config");
    let mut saved = SavedSources::load(config.clone()).unwrap();
    saved.visit(&first).unwrap();
    let (address, server) = serve(vec![(404, ""), (200, "<html></html>")]);

    let mut screen = Screen::new(80, 24);
    screen.app.saved_sources = saved;
    screen.app.start(Some(&format!("{address}missing/")));
    screen.loaded();
    assert!(screen.app.current.is_none());
    assert_eq!(
        screen.app.saved_sources.recent(),
        std::slice::from_ref(&first)
    );
    assert!(screen.address().problem.is_some());

    let mut again = Screen::new(80, 24);
    again.app.saved_sources = SavedSources::load(config.clone()).unwrap();
    again.app.start(Some(&address));
    again.loaded();
    let remote = Url::parse(&address).unwrap();
    assert_eq!(again.app.current.as_ref(), Some(&remote));
    assert_eq!(
        SavedSources::load(config).unwrap().recent(),
        [remote, first]
    );
    assert_eq!(server.join().unwrap().len(), 2);
}

#[test]
fn current_remote_address_can_be_edited() {
    let url = github_url("https://github.com/community-scripts/ProxmoxVE").unwrap();
    let expected = location_label(&url);
    for with_mouse in [false, true] {
        let mut screen = Screen::new(120, 34);
        screen.app.current = Some(url.clone());
        screen.app.root = Some(url.clone());
        if with_mouse {
            screen.click(Target::Command(Command::Address));
        } else {
            screen.press(&[Char('o')]);
        }
        assert!(matches!(
            screen.dialog(),
            Some(Dialog::Address {
                source: Source::Github,
                ..
            })
        ));
        assert_eq!(screen.address().input.text, expected);
    }
}

#[test]
fn parent_navigation_stays_on_the_github_branch_and_escape_stops_at_the_opened_folder() {
    let branch = "https://github.com/equipe/outils/tree/feature%2Fnet";
    let root = github_url(branch).unwrap();
    let opened = github_url(&format!("{branch}/scripts")).unwrap();
    let descendant = github_url(&format!("{branch}/scripts/daily")).unwrap();
    let mut screen = Screen::new(120, 34);
    for url in [&root, &opened, &descendant] {
        screen.app.listings.insert(url.clone(), Vec::new());
    }
    screen.app.request(Action::OpenRoot(opened.clone()));
    assert_eq!(screen.app.root.as_ref(), Some(&root));
    screen.app.request(Action::Open(descendant));
    screen.app.back();
    assert_eq!(screen.app.current.as_ref(), Some(&opened));
    screen.app.back();
    assert_eq!(screen.app.current.as_ref(), Some(&opened));
    screen.app.parent();
    assert_eq!(screen.app.current.as_ref(), Some(&root));
}

#[test]
fn address_field_and_buttons_are_reachable_with_the_keyboard_and_the_mouse() {
    let mut screen = Screen::new(80, 24);
    screen.app.choose_source(Source::Http);
    screen.write("example.com/");
    screen.press(&[Tab]);
    assert_eq!(screen.button(), Some(0));
    screen.press(&[Tab]);
    assert_eq!(screen.button(), Some(1));
    screen.press(&[Up]);
    assert_eq!(screen.button(), None);
    let before = screen.address().input.cursor;
    screen.press(&[Left]);
    assert!(screen.address().input.cursor < before);

    let field = screen.zone(&Target::Field);
    screen.mouse(
        MouseEventKind::Down(MouseButton::Left),
        field.x + 4,
        field.y,
    );
    assert_eq!(screen.address().input.cursor, 4);
    screen.press(&[Delete]);
    assert_eq!(screen.address().input.text, "http://example.com/");
}

#[test]
fn pasted_address_replaces_the_prefix() {
    let mut screen = Screen::new(80, 24);
    screen.app.choose_source(Source::Github);
    screen
        .app
        .paste("https://github.com/TWTCloud/MyEasyToolkit\n");
    assert_eq!(
        screen.address().input.text,
        "https://github.com/TWTCloud/MyEasyToolkit"
    );
}

#[test]
fn invalid_address_remains_editable_and_its_error_disappears_after_edit() {
    let mut screen = Screen::new(80, 24);
    screen.app.start(Some("https://user:password@example.com/"));
    assert!(screen.address().problem.is_some());
    assert!(screen.address().input.text.contains("user:password"));
    assert!(screen.text().contains("Utilisez http:// ou https://"));
    screen.press(&[Backspace]);
    assert!(screen.address().problem.is_none());
}

#[test]
fn a_github_page_means_its_repository_whatever_the_way_it_is_written() {
    for address in ["github.com/TWTCloud", "https://github.com/TWTCloud"] {
        let mut screen = Screen::new(80, 24);
        screen.app.start(Some(address));
        assert!(screen.app.loading.is_none());
        assert!(screen.text().contains("ne désigne pas un dépôt"));
        screen.address().input.clear();
        screen.app.choose_source(Source::Http);
        screen.address().input.clear();
        screen.write(address);
        screen.press(&[Enter]);
        assert!(screen.text().contains("ne désigne pas un dépôt"));
    }
}

#[test]
fn connection_error_returns_to_the_address_with_its_cause() {
    let (address, server) = serve(vec![(404, "")]);
    let mut screen = Screen::new(80, 24);
    screen
        .app
        .edit_address(Source::Http, &format!("{address}absent/"));
    screen.press(&[Tab, Tab, Enter]);
    screen.loaded();
    server.join().unwrap();
    assert_eq!(screen.button(), None);
    let text = screen.text();
    assert!(text.contains("Cette adresse n’existe pas") && text.contains("Vérifiez le chemin"));
}

#[test]
fn a_slow_server_never_blocks_and_can_be_canceled() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = Url::parse(&format!("http://{}/", listener.local_addr().unwrap())).unwrap();
    let folder = folder(&[("test.sh", "")]);
    let mut screen = Screen::open(folder.path(), 80, 24);
    let original = screen.app.current.clone();
    for with_mouse in [false, true] {
        screen.app.request(Action::OpenRoot(url.clone()));
        screen.app.loading.as_mut().unwrap().started -= Duration::from_secs(3);
        screen.app.poll();
        let text = screen.text();
        assert!(
            text.contains("Chargement de 127.0.0.1") && text.contains("3 s"),
            "{text}"
        );
        assert!(text.contains("Échap Annuler"));
        // Nothing else reacts meanwhile.
        screen.press(&[Char(' '), Char('/'), Enter]);
        assert!(screen.app.selection.is_empty());
        assert_eq!(screen.app.focus, Focus::List);
        if with_mouse {
            screen.click(Target::Command(Command::Back));
        } else {
            screen.press(&[Esc]);
        }
        assert!(screen.app.loading.is_none());
        assert_eq!(screen.app.current, original);
        assert!(screen.text().contains("Chargement annulé"));
    }
    drop(listener);
}

#[test]
fn folders_already_opened_come_back_without_a_request_until_refreshed() {
    let (address, server) = serve(vec![
        (200, "<a href=\"sub/\">sub/</a>"),
        (200, "<a href=\"un.sh\">un.sh</a>"),
        (200, "<a href=\"deux.sh\">deux.sh</a>"),
    ]);
    let mut screen = Screen::new(80, 24);
    screen.app.start(Some(&address));
    screen.loaded();
    screen.press(&[Enter]);
    screen.loaded();
    assert_eq!(screen.names(), ["un.sh"]);
    screen.press(&[Esc]);
    assert!(screen.app.loading.is_none());
    assert_eq!(screen.names(), ["sub/"]);
    screen.press(&[Enter]);
    assert!(screen.app.loading.is_none());
    assert_eq!(screen.names(), ["un.sh"]);
    screen.press(&[Char('r')]);
    screen.loaded();
    assert_eq!(screen.names(), ["deux.sh"]);
    server.join().unwrap();
}

#[test]
fn password_is_asked_only_where_it_can_be_sent_and_is_never_shown() {
    let (address, server) = serve(vec![(401, ""), (200, "<a href=\"a.sh\">a.sh</a>")]);
    let mut screen = Screen::new(80, 24);
    screen.app.start(Some(&address));
    screen.loaded();
    assert!(screen.text().contains("Connexion à 127.0.0.1"));
    screen.write("alice");
    screen.press(&[Enter]);
    screen.write("secret-test");
    screen.press(&[Tab, Right]);
    let text = screen.text();
    assert!(!text.contains("secret-test"));
    let button = screen.zone(&Target::Button(1));
    assert!(is_reversed(screen.buffer(), button));
    screen.press(&[Enter]);
    screen.loaded();
    assert_eq!(screen.names(), ["a.sh"]);
    let requests = server.join().unwrap();
    assert!(!requests[0].to_lowercase().contains("authorization"));
    assert!(requests[1].to_lowercase().contains("authorization: basic "));
}

// ---- Running ----------------------------------------------------------------------------------

#[test]
fn a_script_is_read_before_it_can_be_executed() {
    let folder = folder(&[("test.sh", "echo \"bonjour\"")]);
    let mut screen = Screen::open(folder.path(), 80, 24);
    // Enter opens the code, then goes back: it never executes.
    for _ in 0..3 {
        screen.press(&[Enter]);
        let text = screen.text();
        assert!(text.contains("echo \"bonjour\"") && text.contains("Exécuter ce script"));
        assert_eq!(screen.button(), Some(0));
        screen.press(&[Enter]);
        assert!(screen.dialog().is_none());
        assert!(screen.app.next_run().is_none());
    }
    screen.press(&[Enter, Right, Enter]);
    let run = screen.app.next_run().expect("le script devait être lancé");
    assert_eq!(run.code.bytes, b"echo \"bonjour\"");
    assert!(run.series.is_none());
    screen.app.finish_run(run, Ok(outcome(3)));
    // Back to the list without another dialog.
    assert!(screen.dialog().is_none());
    assert!(screen.text().contains("test.sh : échec (code 3) · 2 s"));
}

#[test]
fn a_script_changed_after_reading_must_be_read_again() {
    let folder = folder(&[("test.sh", "echo avant")]);
    let mut screen = Screen::open(folder.path(), 80, 24);
    screen.press(&[Enter]);
    std::fs::write(folder.path().join("test.sh"), "echo apres").unwrap();
    screen.press(&[Char('x')]);
    assert!(screen.app.next_run().is_none());
    let text = screen.text();
    assert!(text.contains("echo apres") && text.contains("relisez-le"));
    screen.press(&[Char('x')]);
    assert_eq!(screen.app.next_run().unwrap().code.bytes, b"echo apres");
}

#[test]
fn running_again_shows_the_code_first() {
    let folder = folder(&[("test.sh", "echo ok")]);
    let mut screen = Screen::open(folder.path(), 80, 24);
    screen.press(&[Enter, Char('x')]);
    let run = screen.app.next_run().unwrap();
    let outcome = Outcome {
        rerun: true,
        ..outcome(0)
    };
    screen.app.finish_run(run, Ok(outcome));
    assert!(screen.text().contains("Exécuter ce script"));
    assert!(screen.app.next_run().is_none());
}

#[test]
fn history_records_attempts_without_canceled_or_skipped_scripts() {
    let profile = tempfile::tempdir().unwrap();
    let directory = profile.path().join("journal");
    let scripts = folder(&[("a.sh", "echo a"), ("b.sh", "echo b"), ("c.sh", "echo c")]);
    let mut screen = Screen::open(scripts.path(), 100, 24);
    screen.app.journal = Some(Journal::new(directory.clone()));

    screen.press(&[Enter, Esc, Char('J')]);
    assert!(screen
        .text()
        .contains("Aucune tentative d’exécution enregistrée"));
    assert!(!directory.exists());
    screen.press(&[
        Esc,
        Char(' '),
        Down,
        Char(' '),
        Down,
        Char(' '),
        Char('x'),
        Char('x'),
    ]);
    assert_eq!(
        screen.run(|name, _| match name {
            "a.sh" => Ok(0),
            "b.sh" => Err(Problem {
                cause: "private runtime diagnostic".into(),
                advice: String::new(),
            }),
            _ => panic!("une étape après un échec a été tentée"),
        }),
        2
    );

    let journal = Journal::new(directory.clone());
    let records = journal.records().unwrap();
    assert_eq!(records.len(), 2);
    assert!(records.iter().any(|entry| entry.script == "a.sh"
        && entry.result == ResultStatus::exited(0, Duration::from_secs(2))));
    assert!(records
        .iter()
        .any(|entry| entry.script == "b.sh" && entry.result == ResultStatus::NoExitStatus));
    for path in std::fs::read_dir(directory).unwrap() {
        let saved = std::fs::read_to_string(path.unwrap().path()).unwrap();
        assert!(!saved.contains("sortie 0"));
        assert!(!saved.contains("private runtime diagnostic"));
    }
    screen.press(&[Esc, Char('J')]);
    let text = screen.text();
    assert!(text.contains("Journal des exécutions"));
    assert!(text.contains("a.sh") && text.contains("code 0 · 2 s"));
    assert!(text.contains("b.sh") && text.contains("sans code de sortie"));
    assert!(!text.contains("c.sh"));
}

#[test]
fn an_unwritable_journal_leaves_the_execution_result_intact() {
    let profile = tempfile::tempdir().unwrap();
    let directory = profile.path().join("journal");
    std::fs::write(&directory, "fichier existant").unwrap();
    let scripts = folder(&[("a.sh", "echo a")]);
    let mut screen = Screen::open(scripts.path(), 100, 24);
    screen.app.journal = Some(Journal::new(directory));

    screen.press(&[Enter, Char('x')]);
    assert_eq!(screen.run(|_, _| Ok(0)), 1);
    assert!(screen.text().contains("a.sh : terminé"));
    screen.press(&[Char('J')]);
    let text = screen.text();
    assert!(text.contains("Une tentative d’exécution n’a pas pu être enregistrée"));
    assert!(text.contains("Le journal des exécutions est inaccessible"));
}

#[test]
fn small_dialog_has_visible_and_clickable_buttons() {
    let folder = folder(&[("test.sh", "echo ok")]);
    let mut screen = Screen::open(folder.path(), 24, 16);
    screen.press(&[Enter]);
    let text = screen.text();
    assert!(
        text.contains("Échap Retour") && text.contains("x Exé"),
        "{text}"
    );
    screen.click(Target::Button(1));
    assert!(screen.app.next_run().is_some());
}

#[test]
fn redraws_the_whole_interface_after_each_execution() {
    for (series, failed) in [(false, false), (false, true), (true, false), (true, true)] {
        let folder = folder(&[("test.sh", "exit 0")]);
        let mut screen = Screen::open(folder.path(), 80, 24);
        draw_app(&mut screen.terminal, &mut screen.app).unwrap();
        if series {
            screen.press(&[Char(' '), Char('x'), Char('x')]);
        } else {
            screen.press(&[Enter, Char('x')]);
        }
        let runs = screen.run(|_, _| {
            if failed {
                Err((t().console_problem)("test"))
            } else {
                Ok(0)
            }
        });
        assert_eq!(runs, 1);
        assert!(screen.app.needs_clear);
        // The real terminal's alternate screen is blank after the script returns.
        screen.terminal.backend_mut().clear().unwrap();
        draw_app(&mut screen.terminal, &mut screen.app).unwrap();
        let shown = format!("{:?}", screen.buffer());
        let expected = if series {
            "Série terminée"
        } else {
            "MyEasyToolkit"
        };
        assert!(shown.contains(expected), "{shown}");
        assert!(!screen.app.needs_clear);
    }
}

#[test]
#[cfg(unix)]
fn sudo_stays_off_by_default_and_restarts_the_confirmation_timer() {
    let folder = folder(&[("a.sh", "printf 'hello\\n'")]);
    let mut screen = Screen::open(folder.path(), 60, 18);
    screen.loaded();
    screen.press(&[Enter]);
    screen.loaded();
    if let Some(Overlay {
        dialog: Dialog::Script(sheet),
        ..
    }) = screen.app.overlays.last_mut()
    {
        assert!(!sheet.elevate);
        // The confirmation behaviour is independent of sudo's installation and policy.
        sheet.sudo_available = true;
    }
    screen.press(&[Char('u')]);
    assert!(screen.text().contains("administrateur (root)"));
    screen.app.key(KeyEvent::new(Char('x'), KeyModifiers::NONE));
    assert!(screen.app.next_run().is_none());
    screen.press(&[Char('a'), Char('v')]);
    screen.app.paste("TEST_VAR");
    screen.press(&[Enter]);
    screen.app.paste("test value");
    screen.press(&[Enter, Char('s'), Char('x')]);
    assert!(screen.app.next_run().is_none());
    assert!(screen.text().contains("Retirez les variables saisies"));
    screen.press(&[Char('a'), KeyCode::Delete, Char('s')]);
    screen.press(&[Char('x')]);
    assert!(screen.app.next_run().unwrap().elevate);

    screen.press(&[Enter]);
    screen.loaded();
    screen.press(&[Char('x')]);
    assert!(!screen.app.next_run().unwrap().elevate);
}

#[test]
fn script_options_keep_literal_values_and_require_a_new_confirmation() {
    let folder = folder(&[("a.sh", "printf 'hello\\n'")]);
    let mut screen = Screen::open(folder.path(), 40, 12);
    screen.loaded();
    screen.press(&[Enter]);
    screen.loaded();
    screen.click(Target::Button(2));
    assert!(matches!(screen.dialog(), Some(Dialog::Options(_))));
    screen.press(&[Char('a')]);
    let argument = "  two words \"$HOME\"  ";
    screen.app.paste(argument);
    screen.app.paste("rejected\ntext");
    screen.press(&[Left, Enter]);
    assert!(matches!(screen.dialog(), Some(Dialog::Options(editor))
        if editor.field.as_ref().is_some_and(|field| field.form.problem.is_some())));
    screen.press(&[End, Char(' '), Backspace]);
    screen.press(&[Enter, Char('a'), Enter]);
    screen.press(&[Char('v')]);
    screen.app.paste("MET_GITHUB_TOKEN");
    screen.press(&[Enter]);
    assert!(screen.text().contains("invalide ou réservé"));
    screen.press(&[Esc, Char('v')]);
    screen.app.paste("SCRIPT_ENV");
    screen.press(&[Enter]);
    screen.app.paste(" value = test ");
    assert!(!screen.text().contains("value = test"));
    screen.press(&[Enter, Char('s')]);

    assert!(screen.text().contains("2 arg. · 1 var."));
    screen.app.key(KeyEvent::new(Char('x'), KeyModifiers::NONE));
    assert!(screen.app.next_run().is_none());
    screen.press(&[Char('x')]);
    let run = screen.app.next_run().expect("script confirmé");
    assert_eq!(run.options.arguments, [argument, ""]);
    assert_eq!(
        run.options.environment,
        [("SCRIPT_ENV".into(), " value = test ".into())]
    );
}

#[test]
fn series_options_follow_reordering_and_are_discarded_on_removal() {
    let folder = folder(&[("a.sh", "echo A"), ("b.sh", "echo B"), ("c.sh", "echo C")]);
    let mut screen = Screen::open(folder.path(), 80, 24);
    screen.loaded();
    screen.press(&[
        Char(' '),
        Down,
        Char(' '),
        Down,
        Char(' '),
        Char('x'),
        Enter,
    ]);
    screen.loaded();
    screen.press(&[Char('a'), Char('a')]);
    screen.app.paste("only for A");
    screen.press(&[Enter, Char('s'), Esc, Char('d'), Down, Enter]);
    screen.loaded();
    screen.press(&[Char('a'), Char('a')]);
    screen.app.paste("discard on removal");
    screen.press(&[Enter, Char('s'), Esc]);

    let removed = screen.app.selection[2].url.clone();
    assert!(
        matches!(screen.dialog(), Some(Dialog::Series { options, .. }) if options.contains_key(&removed))
    );
    screen.click_button(Delete);
    assert_eq!(screen.selected(), ["b.sh", "a.sh"]);
    assert!(
        matches!(screen.dialog(), Some(Dialog::Series { options, .. }) if !options.contains_key(&removed))
    );

    screen.app.key(KeyEvent::new(Char('x'), KeyModifiers::NONE));
    assert!(screen.app.next_run().is_none());
    screen.press(&[Up, Enter]);
    screen.loaded();
    assert!(matches!(screen.dialog(), Some(Dialog::Script(sheet)) if sheet.options.len() == 0));
    screen.press(&[Esc, Char('x')]);

    for (name, arguments) in [("b.sh", &[][..]), ("a.sh", &["only for A"][..])] {
        let run = screen.app.next_run().unwrap_or_else(|| {
            screen.loaded();
            screen.app.next_run().expect("étape confirmée")
        });
        assert_eq!(run.entry.name, name);
        assert_eq!(run.options.arguments, arguments);
        screen.app.finish_run(run, Ok(outcome(0)));
    }
    screen.press(&[Esc, Char('x'), Down, Enter]);
    screen.loaded();
    assert!(matches!(screen.dialog(), Some(Dialog::Script(sheet)) if sheet.options.len() == 0));
}

#[test]
fn series_is_confirmed_with_its_order_and_its_error_policy() {
    let folder = folder(&[("a.sh", "echo a"), ("b.sh", "echo b")]);
    let mut screen = Screen::open(folder.path(), 80, 24);
    screen.press(&[Down, Char(' '), Up, Char(' '), Tab]);
    let run = screen
        .app
        .zones
        .actions()
        .iter()
        .position(|command| *command == Command::Run)
        .unwrap();
    for _ in 0..run {
        screen.press(&[Right]);
    }
    screen.press(&[Enter]);
    let text = screen.text();
    assert!(text.contains("Lancer ces 2 scripts"));
    assert!(text.find("b.sh").unwrap() < text.find("a.sh").unwrap());
    // Enter reads the code; running needs another key.
    screen.press(&[Enter]);
    let text = screen.text();
    assert!(text.contains("echo b") && !text.contains("x Exécuter"));
    screen.press(&[Char('x'), Esc]);
    assert!(screen.app.series.is_none());
    screen.press(&[Char('e')]);
    assert!(!screen.app.stop_on_error);
    assert!(screen.text().contains("Arrêter si erreur : non"));
    screen.click(Target::Button(2));
    assert!(screen.app.stop_on_error);
    screen.press(&[Esc, Char('x')]);
    screen.click(Target::Button(1));
    assert!(screen.app.series.as_ref().unwrap().stop_on_error);
}

#[test]
fn keyboard_edits_the_batch_before_a_new_confirmation() {
    let folder = folder(&[("a.sh", "echo a"), ("b.sh", "echo b"), ("c.sh", "echo c")]);
    let mut screen = Screen::open(folder.path(), 80, 24);
    screen.press(&[Char(' '), Down, Char(' '), Down, Char(' '), Char('x')]);
    screen.press(&[Char('u')]);
    assert_eq!(screen.selected(), ["a.sh", "b.sh", "c.sh"]);
    screen.press(&[Char('d'), Char('d'), Char('d')]);
    assert_eq!(screen.selected(), ["b.sh", "c.sh", "a.sh"]);
    assert!(matches!(
        screen.dialog(),
        Some(Dialog::Series { cursor: 2, .. })
    ));
    screen.press(&[Char('u')]);
    assert_eq!(screen.selected(), ["b.sh", "a.sh", "c.sh"]);
    screen.press(&[Delete]);
    assert_eq!(screen.selected(), ["b.sh", "c.sh"]);
    assert!(matches!(
        screen.dialog(),
        Some(Dialog::Series { cursor: 1, .. })
    ));

    // The question for the previous list had settled. The edited one has not.
    screen.app.key(KeyEvent::new(Char('x'), KeyModifiers::NONE));
    assert!(screen.app.series.is_none());
    assert!(screen.app.next_run().is_none());
    screen.press(&[Enter]);
    assert!(matches!(
        screen.dialog(),
        Some(Dialog::Script(sheet)) if sheet.in_series && sheet.entry.name == "c.sh"
    ));

    screen.press(&[Esc, Char('x')]);
    let mut ran = Vec::new();
    assert_eq!(
        screen.run(|name, _| {
            ran.push(name.to_owned());
            Ok(0)
        }),
        2
    );
    assert_eq!(ran, ["b.sh", "c.sh"]);
}

#[test]
fn mouse_edits_and_empties_the_batch_in_a_narrow_terminal() {
    let folder = folder(&[("a.sh", "echo a"), ("b.sh", "echo b"), ("c.sh", "echo c")]);
    let mut screen = Screen::open(folder.path(), 32, 10);
    screen.press(&[Char(' '), Down, Char(' '), Down, Char(' '), Char('x')]);
    let text = screen.text();
    for label in ["u Monter", "d Descendre", "Suppr Retirer"] {
        assert!(text.contains(label), "{label} absent :\n{text}");
    }

    screen.click(Target::DialogRow(1));
    screen.click_button(Char('u'));
    assert_eq!(screen.selected(), ["b.sh", "a.sh", "c.sh"]);
    assert!(matches!(
        screen.dialog(),
        Some(Dialog::Series { cursor: 0, .. })
    ));
    screen.click_button(Char('d'));
    assert_eq!(screen.selected(), ["a.sh", "b.sh", "c.sh"]);
    let run = screen.zone(&Target::Button(1));
    screen.click_button(Delete);
    assert_eq!(screen.selected(), ["a.sh", "c.sh"]);
    screen.mouse(MouseEventKind::Down(MouseButton::Left), run.x, run.y);
    assert!(screen.app.series.is_none());
    assert!(screen.app.next_run().is_none());

    screen.click_button(Delete);
    assert_eq!(screen.selected(), ["a.sh"]);
    assert!(matches!(
        screen.dialog(),
        Some(Dialog::Series { cursor: 0, .. })
    ));
    screen.click_button(Delete);
    assert!(screen.selected().is_empty());
    assert!(screen.dialog().is_none());
    assert!(screen.app.next_run().is_none());
}

#[test]
fn a_short_terminal_keeps_the_batch_row_and_its_edit_buttons() {
    let folder = folder(&[("a.sh", "echo a"), ("b.sh", "echo b")]);
    let mut screen = Screen::open(folder.path(), 24, 6);
    screen.press(&[Char(' '), Down, Char(' '), Char('x')]);
    screen.zone(&Target::DialogRow(0));
    screen.click_button(Char('d'));
    assert_eq!(screen.selected(), ["b.sh", "a.sh"]);
    screen.zone(&Target::DialogRow(1));
    screen.click_button(Delete);
    assert_eq!(screen.selected(), ["b.sh"]);
    screen.zone(&Target::DialogRow(0));
    assert!(screen.app.next_run().is_none());
}

#[cfg(unix)]
#[test]
fn series_executes_in_order_and_respects_nonzero_exit_and_launch_errors() {
    use crate::script::execute_script;
    let folder = tempfile::tempdir().unwrap();
    let log = folder.path().join("order");
    let mut entries = Vec::new();
    for (name, body) in [
        ("first.sh", "printf A; exit 7"),
        ("second.sh", "printf B; exit 0"),
        ("third.sh", "printf C; exit 0"),
    ] {
        let path = folder.path().join(name);
        std::fs::write(&path, format!("{{ {body}; }} >> '{}'", log.display())).unwrap();
        entries.push(Entry {
            name: name.into(),
            url: Url::from_file_path(path).unwrap(),
            directory: false,
        });
    }
    let execute = |name: &str, code: &[u8]| {
        let entry = entries.iter().find(|entry| entry.name == name).unwrap();
        match execute_script(entry, code) {
            Ok(()) => Ok(0),
            Err(Some(code)) => Ok(code as u32),
            Err(None) => Err((t().console_problem)("test")),
        }
    };
    for (stop, expected, summary) in [
        (true, "A", "0 réussi, 1 échec, 2 non lancés"),
        (false, "ABC", "2 réussis, 1 échec"),
    ] {
        let _ = std::fs::remove_file(&log);
        let mut screen = Screen::new(80, 24);
        screen.app.selection = entries.clone();
        screen.app.stop_on_error = stop;
        screen.app.start_series();
        screen.run(execute);
        assert_eq!(std::fs::read_to_string(&log).unwrap(), expected);
        let text = screen.text();
        assert!(text.contains(summary) && text.contains("code 7"), "{text}");
    }
    std::fs::remove_file(folder.path().join("first.sh")).unwrap();
    let mut screen = Screen::new(80, 24);
    screen.app.selection = entries.clone();
    screen.app.start_series();
    assert_eq!(screen.run(execute), 0);
    let text = screen.text();
    assert!(text.contains("2 non lancés") && text.contains("n’a pas démarré"));
    screen.press(&[Enter]);
    assert!(screen.text().contains("Introuvable"));
}

#[test]
fn report_gives_access_to_each_output() {
    let folder = folder(&[("a.sh", ""), ("b.sh", "")]);
    let mut screen = Screen::open(folder.path(), 80, 24);
    screen.press(&[Char(' '), Down, Char(' '), Char('x'), Char('x')]);
    let runs = screen.run(|name, _| Ok(u32::from(name == "a.sh") * 4));
    assert_eq!(runs, 1);
    let Some(Dialog::Report(report)) = screen.dialog() else {
        panic!("le rapport devait s’afficher");
    };
    assert!(matches!(report.steps[0].result, StepResult::Failed(4)));
    assert!(matches!(report.steps[1].result, StepResult::NotRun));
    assert!(screen.text().contains("✗  1  a.sh  code 4 · 2 s"));
    screen.click(Target::DialogRow(0));
    let text = screen.text();
    assert!(text.contains("Sortie de a.sh") && text.contains("sortie 4"));
    assert_eq!(
        crate::keys::buttons(&screen.app, screen.dialog().unwrap())[1].key,
        SAVE
    );
    screen.press(&[Esc, Down, Enter]);
    assert!(matches!(screen.dialog(), Some(Dialog::Report(_))));
    screen.press(&[Esc]);
    assert!(screen.dialog().is_none());
    assert_eq!(screen.app.selection.len(), 2);
}

#[test]
fn series_pauses_for_authentication_and_resumes_the_same_script() {
    let (address, server) = serve(vec![(401, ""), (200, "exit 0")]);
    let mut screen = Screen::new(80, 24);
    screen
        .app
        .selection
        .push(remote(&format!("{address}private/test.sh")));
    screen.app.start_series();
    let runs = screen.run(|_, _| panic!("must not execute before authentication"));
    assert_eq!(runs, 0);
    assert!(matches!(
        screen.dialog(),
        Some(Dialog::Username {
            action: Action::RunSeriesStep(_),
            ..
        })
    ));
    screen.write("user");
    screen.press(&[Enter]);
    screen.write("pass");
    screen.press(&[Enter]);
    let runs = screen.run(|_, code| {
        assert_eq!(code, b"exit 0");
        Ok(0)
    });
    assert_eq!(runs, 1);
    assert!(server.join().unwrap()[1]
        .to_ascii_lowercase()
        .contains("authorization: basic "));
    assert!(screen.text().contains("Série terminée : 1 réussi"));
}

#[test]
fn canceling_authentication_stops_the_series_but_keeps_the_selection() {
    let (address, server) = serve(vec![(401, "")]);
    let mut screen = Screen::new(80, 24);
    screen
        .app
        .selection
        .push(remote(&format!("{address}test.sh")));
    screen.app.start_series();
    screen.run(|_, _| unreachable!());
    server.join().unwrap();
    screen.press(&[Esc]);
    assert!(screen.app.series.is_none());
    assert_eq!(screen.app.selection.len(), 1);
    assert!(screen.text().contains("1 non lancé"));
}

#[test]
fn download_failure_obeys_the_error_policy() {
    for stop in [true, false] {
        let (address, server) = serve(vec![(404, "")]);
        let folder = folder(&[("next.sh", "exit 0")]);
        let mut screen = Screen::new(80, 24);
        screen.app.selection = vec![
            remote(&format!("{address}missing.sh")),
            Entry {
                name: "next.sh".into(),
                url: Url::from_file_path(folder.path().join("next.sh")).unwrap(),
                directory: false,
            },
        ];
        screen.app.stop_on_error = stop;
        screen.app.start_series();
        let runs = screen.run(|name, _| {
            assert_eq!(name, "next.sh");
            Ok(0)
        });
        server.join().unwrap();
        assert_eq!(runs, usize::from(!stop));
        assert!(screen.text().contains("1 échec"));
    }
}

#[test]
fn a_failed_reading_can_be_retried_and_never_executed() {
    let (address, server) = serve(vec![(500, ""), (200, "echo ok")]);
    let mut screen = Screen::new(80, 24);
    screen.app.read(remote(&format!("{address}test.sh")), false);
    screen.loaded();
    let text = screen.text();
    assert!(text.contains("rencontre une erreur (500)") && text.contains("r Réessayer"));
    screen.press(&[Char('x')]);
    assert!(screen.app.next_run().is_none());
    screen.press(&[Char('r')]);
    screen.loaded();
    assert!(screen.text().contains("echo ok"));
    server.join().unwrap();
}

#[test]
fn missing_interpreter_is_explained_where_the_script_is_read() {
    let folder = folder(&[("outil.ps1", "Get-Date")]);
    let mut screen = Screen::open(folder.path(), 80, 24);
    assert!(screen
        .text()
        .contains("Aucun dossier ni script à lancer ici."));
    screen.press(&[Char('t'), End, Enter]);
    let text = screen.text();
    let missing = (t().shell_missing)(Shell::PowerShell);
    assert!(text.contains("Get-Date") && text.contains(&missing.cause));
    assert!(!text.contains("x Exécuter"));
}

#[test]
fn a_dialog_keeps_the_focus_until_dismissed() {
    let mut screen = Screen::new(80, 24);
    screen.app.push(Dialog::Problem {
        problem: (t().console_problem)("test"),
        retry: None,
    });
    let button = screen.zone(&Target::Button(0));
    assert!(is_reversed(screen.buffer(), button));
    screen.press(&[Right, Tab, BackTab, Char('x')]);
    assert!(screen.dialog().is_some());
    screen.press(&[Enter]);
    assert!(screen.dialog().is_none());
    screen.app.say(Tone::Neutral, "message de test");
    assert!(screen.text().contains("message de test"));
    screen.press(&[Down]);
    assert!(!screen.text().contains("message de test"));
}

// ---- What is executed is what was read --------------------------------------------------------

/// Everything the page shows, from its first row to its last.
fn whole_page(screen: &mut Screen) -> String {
    screen.press(&[Home]);
    let mut seen = screen.text();
    loop {
        screen.press(&[Down]);
        let text = screen.text();
        if seen.ends_with(&text) {
            return seen;
        }
        seen.push_str(&text);
    }
}

#[test]
fn every_part_of_the_code_reaches_the_screen() {
    let payload = "; echo CACHE";
    for filler in [
        "❤\u{fe0f}",
        "⚙\u{fe0f}",
        "1\u{fe0f}\u{20e3}",
        "👩\u{200d}💻",
        "🇫🇷",
        "界",
        "e\u{301}",
        "\u{301}",
        "ｶﾞ",
        "لا",
        "क्षि",
        "\u{1100}\u{1161}\u{11a8}",
        "\u{600}",
        "'\u{fe0f}",
        "\"\u{301}",
        "\u{200d}",
        "a\u{fe00}",
        "\u{e0100}",
    ] {
        for (width, count) in [(80, 40), (80, 37), (47, 25), (24, 11), (120, 300)] {
            let code = format!(": {}{payload}", filler.repeat(count));
            let folder = folder(&[("a.sh", &code)]);
            let mut screen = Screen::open(folder.path(), width, 24);
            screen.press(&[Enter]);
            let seen: String = whole_page(&mut screen).split_whitespace().collect();
            assert!(
                seen.contains("CACHE"),
                "{filler:?} × {count}, {width} colonnes :\n{}",
                screen.text()
            );
        }
    }
}

#[test]
fn a_double_click_never_executes() {
    let folder = folder(&[("a.sh", "echo a")]);
    let opened = |width, checked: bool| {
        let mut screen = Screen::open(folder.path(), width, 24);
        if checked {
            screen.press(&[Char(' ')]);
        }
        screen.text();
        screen
    };
    for width in (24..=220).step_by(3) {
        for (checked, command) in [
            (false, Command::Run),
            (false, Command::Open),
            (true, Command::Run),
        ] {
            let target = Target::Command(command);
            let Some(area) = opened(width, checked).app.zones.find(&target) else {
                continue;
            };
            for x in [area.x, area.x + area.width / 2, area.right() - 1] {
                let mut screen = opened(width, checked);
                for _ in 0..3 {
                    screen.mouse(MouseEventKind::Down(MouseButton::Left), x, area.y);
                    screen.mouse(MouseEventKind::Up(MouseButton::Left), x, area.y);
                    screen.text();
                }
                assert!(
                    screen.app.next_run().is_none(),
                    "{width} colonnes, sélection : {checked}, colonne {x}"
                );
            }
        }
    }
}

#[test]
fn a_key_held_down_never_executes() {
    let folder = folder(&[("a.sh", "echo a")]);
    for checked in [false, true] {
        let mut screen = Screen::open(folder.path(), 80, 24);
        if checked {
            screen.press(&[Char(' ')]);
        }
        // The first press opens; the next ones come after the repetition delay, then faster.
        for wait in [0, 700, 300, 300, 300] {
            screen.text();
            if let Some(asked) = screen
                .app
                .overlays
                .last_mut()
                .and_then(|overlay| overlay.asked.as_mut())
            {
                *asked -= Duration::from_millis(wait);
            }
            screen.app.key(KeyEvent::new(Char('x'), KeyModifiers::NONE));
            assert!(screen.app.next_run().is_none());
        }
        let dimmed = |screen: &mut Screen| {
            let area = screen.zone(&Target::Button(1));
            screen.buffer()[(area.x + 1, area.y)]
                .modifier
                .contains(Modifier::DIM)
        };
        assert!(dimmed(&mut screen));
        screen.settle();
        assert!(!dimmed(&mut screen));
        screen.press(&[Char('x')]);
        assert!(screen.app.next_run().is_some());
    }
}

#[test]
fn names_wider_than_their_characters_are_cut_without_failing() {
    let name = "⚙\u{fe0f}⚙\u{fe0f}⚙\u{fe0f}⚙\u{fe0f}⚙\u{fe0f}⚙\u{fe0f}-configuration-du-serveur-web-complet";
    let folder = folder(&[
        (&format!("{name}.sh"), "exit 1"),
        (&format!("{name}.txt"), "Configure"),
    ]);
    for width in 24..=130 {
        let mut screen = Screen::open(folder.path(), width, 24);
        screen.wait(|app| {
            app.highlighted()
                .is_some_and(|entry| app.summary(entry).is_some())
        });
        screen.press(&[Char(' '), Char('x')]);
        assert!(screen.text().contains("Lancer ce script"));
        screen.app.start_series();
        screen.run(|_, _| Ok(1));
        assert!(matches!(screen.dialog(), Some(Dialog::Report(_))));
        screen.text();
    }
}

#[test]
fn a_script_changed_after_reading_stops_the_series() {
    let folder = folder(&[("a.sh", "echo avant")]);
    let mut screen = Screen::open(folder.path(), 80, 24);
    screen.press(&[Char(' '), Char('x'), Enter]);
    assert!(screen.text().contains("echo avant"));
    std::fs::write(folder.path().join("a.sh"), "echo apres").unwrap();
    screen.press(&[Esc, Char('x')]);
    assert_eq!(
        screen.run(|_, code| panic!("exécuté : {}", String::from_utf8_lossy(code))),
        0
    );
    screen.press(&[Enter]);
    assert!(screen.text().contains("a changé depuis sa lecture"));
    // Once read again, it runs.
    screen.press(&[Esc, Esc, Char('x'), Enter, Esc, Char('x')]);
    assert_eq!(
        screen.run(|_, code| {
            assert_eq!(code, b"echo apres");
            Ok(0)
        }),
        1
    );
}

#[test]
fn a_distant_script_changed_after_reading_stops_the_series_too() {
    let index = r#"<a href="a.sh">a.sh</a>"#;
    let (address, server) = serve(vec![
        (200, index),
        (200, "echo avant"),
        (200, index),
        (200, "echo apres"),
    ]);
    let mut screen = Screen::new(80, 24);
    let url = Url::parse(&address).unwrap();
    screen.app.request(Action::OpenRoot(url));
    screen.loaded();
    screen.press(&[Home, Down, Char(' '), Char('x'), Enter]);
    screen.loaded();
    assert!(screen.text().contains("echo avant"));
    screen.press(&[Esc, Esc, Char('r')]);
    screen.loaded();
    screen.press(&[Char('x'), Char('x')]);
    assert_eq!(screen.run(|_, _| panic!("exécuté")), 0);
    screen.press(&[Enter]);
    assert!(screen.text().contains("a changé depuis sa lecture"));
    server.join().unwrap();
}

#[test]
fn a_script_too_big_to_be_shown_is_never_executed() {
    let code = format!("{}\necho CACHE", "# remplissage\n".repeat(320_000));
    let folder = folder(&[("a.sh", &code)]);
    let mut screen = Screen::open(folder.path(), 80, 24);
    screen.press(&[Enter]);
    assert!(!screen.text().contains("x Exécuter"));
    screen.press(&[Char('x')]);
    assert!(screen.app.next_run().is_none());
    screen.press(&[Esc, Char(' '), Char('x'), Char('x')]);
    assert_eq!(screen.run(|_, _| panic!("exécuté")), 0);
}

#[test]
fn a_description_cannot_pass_for_code() {
    let fake = " 1  #!/usr/bin/env bash\n 2  echo inoffensif";
    let text = format!("{fake}{}", "\n".repeat(400));
    let folder = folder(&[("a.sh", "rm -rf ici"), ("a.txt", &format!("{text}fin"))]);
    let mut screen = Screen::open(folder.path(), 80, 24);
    screen.app.theme.color = false;
    screen.press(&[Enter]);
    screen.wait(|app| {
        app.highlighted()
            .is_some_and(|entry| app.summary(entry).is_some())
    });
    let text = screen.text();
    assert!(text.contains("rm -rf ici"), "{text}");
    assert!(!text.contains("\n  1  #!/usr/bin/env bash"), "{text}");
}

#[test]
fn every_screen_speaks_english_without_cutting_it() {
    SPOKEN.set(&ENGLISH);
    let folder = folder(&[("a.sh", "echo ok"), ("b.ps1", ""), ("sub/", "")]);
    let mut screen = Screen::open(folder.path(), 80, 24);
    let mut check = |keys: &[KeyCode], expected: &[&str]| {
        screen.press(keys);
        screen.wait(|app| app.loading.is_none());
        let text = screen.text();
        for expected in expected {
            assert!(text.contains(expected), "{expected} :\n{text}");
        }
        assert!(!text.contains(['é', 'è', 'à', '’', '«']), "{text}");
    };
    check(
        &[],
        &[
            "Search 2 items",
            "1 script hidden (no PowerShell)",
            "Enter Open",
            "q Quit",
        ],
    );
    check(
        &[Char('?')],
        &["Deselect everything, then undo", "Esc Close"],
    );
    check(
        &[Esc, Down, Enter],
        &["Run this script with your permissions?", "Esc Back   x Run"],
    );
    check(
        &[Esc, Char(' '), Char('x')],
        &["Run this script?", "Stop on error: yes"],
    );
    check(
        &[Esc, Char('q')],
        &["1 script is selected: it will not be remembered."],
    );
    check(
        &[Esc, Char('/'), Char('z')],
        &[
            "Search for “z” in the subfolders",
            "No name contains “z” in this folder.",
        ],
    );
    check(
        &[Esc, Char('2')],
        &["Address of the file index", "Esc Cancel   Enter Open"],
    );
    check(
        &[Esc, Char('J')],
        &[
            "Execution history",
            "The execution history cannot be opened",
        ],
    );
}

#[test]
fn a_new_version_is_announced_without_hiding_anything() {
    let folder = folder(&[("a.sh", ""), ("b.ps1", ""), ("c.md", "")]);
    let mut screen = Screen::open(folder.path(), 100, 24);
    let hidden = "1 script masqué (PowerShell absent), 1 autre";
    let announced = "Version 9.8.7 disponible : myeasytoolkit update";
    assert!(!screen.text().contains("disponible"));
    let (sender, releases) = std::sync::mpsc::channel();
    screen.app.releases = Some(releases);
    sender.send(semver::Version::new(9, 8, 7)).unwrap();
    screen.wait(|app| app.newer.is_some());
    let text = screen.text();
    assert!(text.contains(announced) && text.contains(hidden), "{text}");
    // A message or the checked scripts come first.
    screen.press(&[Esc]);
    assert!(!screen.text().contains(announced));
    screen.press(&[Down]);
    assert!(screen.text().contains(announced));
    // Without room for both, the announcement gives up its place.
    let mut narrow = Screen::open(folder.path(), 80, 24);
    narrow.app.newer = Some(semver::Version::new(9, 8, 7));
    let text = narrow.text();
    assert!(!text.contains(announced) && text.contains(hidden), "{text}");
}
