#[cfg(unix)]
use crate::script::execute_script;
use crate::{
    app::{Action, App, Focus, Mode},
    location::{location_label, Source, SOURCES},
    mouse::mouse,
    repository::{github_url, Entry},
    script::Interpreters,
    view::{
        batch_popup_area, compact_location, draw, draw_app, popup_area, source_layout,
        wrap_description, UiAreas,
    },
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{
    backend::{Backend, TestBackend},
    layout::Rect,
    style::Modifier,
    Terminal,
};
use std::{path::PathBuf, time::Duration};
use unicode_width::UnicodeWidthStr;
use url::Url;

#[test]
fn sources_can_be_chosen_and_contents_reached_with_arrows() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("dossier")).unwrap();
    std::fs::write(dir.path().join("test.sh"), "exit 0").unwrap();
    let mut app = App::new().unwrap();
    app.interpreters.bash = Some(PathBuf::from("bash"));
    app.action(Action::OpenRoot(
        Url::from_directory_path(dir.path()).unwrap(),
    ));
    app.focus_sources();
    let original = app.current.clone();
    assert_eq!(app.source_cursor, Source::Local);
    key(&mut app, KeyCode::Right);
    assert_eq!(app.source_cursor, Source::Http);
    assert_eq!(app.current, original);
    assert!(matches!(app.mode, Mode::Browsing));
    key(&mut app, KeyCode::Right);
    key(&mut app, KeyCode::Right);
    assert_eq!(app.source_cursor, Source::Github);
    key(&mut app, KeyCode::Enter);
    assert!(matches!(app.mode, Mode::Url));
    assert_eq!(app.input.text, "https://github.com/");
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.focus, Focus::Sources);
    assert_eq!(app.source_cursor, Source::Local);
    assert_eq!(app.current, original);
    key(&mut app, KeyCode::Right);
    key(&mut app, KeyCode::Char(' '));
    assert_eq!(app.input.text, "https://");
    key(&mut app, KeyCode::Esc);
    key(&mut app, KeyCode::Down);
    assert_eq!(app.focus, Focus::Contents);
    assert_eq!(app.state.selected(), Some(0));
    key(&mut app, KeyCode::Up);
    assert_eq!(app.focus, Focus::Sources);
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.focus, Focus::Contents);
    assert_eq!(app.current, original);
    key(&mut app, KeyCode::Right);
    assert!(app
        .current
        .as_ref()
        .unwrap()
        .to_file_path()
        .unwrap()
        .ends_with("dossier"));
    key(&mut app, KeyCode::Left);
    assert_eq!(app.current, original);
}

#[test]
fn source_focus_is_distinct_from_the_active_source_and_list() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("test.sh"), "exit 0").unwrap();
    let mut app = App::new().unwrap();
    app.interpreters.bash = Some(PathBuf::from("bash"));
    app.action(Action::OpenRoot(
        Url::from_directory_path(dir.path()).unwrap(),
    ));
    app.focus_sources();
    let areas = UiAreas::new(Rect::new(0, 0, 80, 24));
    let (_, _, _, sources) = source_layout(areas.sources);
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    terminal.draw(|frame| draw(frame, &mut app)).unwrap();
    assert!(terminal.backend().buffer()[(sources[0].x, sources[0].y)]
        .modifier
        .contains(Modifier::REVERSED));
    key(&mut app, KeyCode::Right);
    terminal.draw(|frame| draw(frame, &mut app)).unwrap();
    let buffer = terminal.backend().buffer();
    assert!(buffer[(sources[1].x, sources[1].y)]
        .modifier
        .contains(Modifier::REVERSED));
    assert!(buffer[(sources[0].x, sources[0].y)]
        .modifier
        .contains(Modifier::UNDERLINED));
    assert!(!buffer[(sources[0].x, sources[0].y)]
        .modifier
        .contains(Modifier::REVERSED));
    key(&mut app, KeyCode::Down);
    terminal.draw(|frame| draw(frame, &mut app)).unwrap();
    assert!(!terminal.backend().buffer()[(sources[1].x, sources[1].y)]
        .modifier
        .contains(Modifier::REVERSED));
    assert_eq!(app.source_cursor, Source::Local);
}

#[test]
fn source_labels_and_click_areas_follow_the_same_order_at_each_width() {
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    for width in [24, 28, 32, 54, 80] {
        let screen = Rect::new(0, 0, width, 24);
        let area = UiAreas::new(screen).sources;
        let (prefix, labels, _, bounds) = source_layout(area);
        if width >= 54 {
            assert!(prefix.contains("Choisir une source"));
        } else {
            assert_eq!(prefix, " ");
        }
        for i in 0..3 {
            assert!(bounds[i].width > 0);
            if i > 0 {
                assert!(bounds[i - 1].right() < bounds[i].x);
            }
            let mut app = App::new().unwrap();
            let mut terminal = Terminal::new(TestBackend::new(width, 24)).unwrap();
            terminal.draw(|frame| draw(frame, &mut app)).unwrap();
            let row = (0..width)
                .map(|x| terminal.backend().buffer()[(x, area.y)].symbol())
                .collect::<String>();
            assert!(row.contains(labels[i]), "width {width}: {row}");
            let event = MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: bounds[i].x,
                row: area.y,
                modifiers: KeyModifiers::NONE,
            };
            mouse(&mut app, event, screen);
            assert_eq!(app.input_source, SOURCES[i]);
        }
    }
}

#[test]
fn empty_list_can_return_focus_to_the_sources() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new().unwrap();
    app.action(Action::OpenRoot(
        Url::from_directory_path(dir.path()).unwrap(),
    ));
    app.focus_sources();
    key(&mut app, KeyCode::Down);
    assert_eq!(app.focus, Focus::Contents);
    assert_eq!(app.state.selected(), None);
    key(&mut app, KeyCode::Up);
    assert_eq!(app.focus, Focus::Sources);
    key(&mut app, KeyCode::Tab);
    assert_eq!(app.focus, Focus::Filter);
    key(&mut app, KeyCode::Tab);
    assert_eq!(app.focus, Focus::Contents);
}

#[test]
fn redraws_the_whole_interface_after_single_or_batch_execution() {
    for (batch, failed) in [(false, false), (false, true), (true, false), (true, true)] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.sh");
        std::fs::write(&path, "exit 0").unwrap();
        let entry = Entry {
            name: "test.sh".into(),
            url: Url::from_file_path(path).unwrap(),
            directory: false,
        };
        let mut app = App::new().unwrap();
        app.mode = Mode::Browsing;
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        draw_app(&mut terminal, &mut app).unwrap();
        assert!(format!("{:?}", terminal.backend().buffer()).contains("MyEasyToolkit"));
        if batch {
            app.selected_scripts.push(entry.clone());
            app.start_batch();
        }
        let action = if batch {
            Action::RunBatch(entry)
        } else {
            Action::Run(entry)
        };
        app.action_with_runner(action, &mut |_, _, _, _| {
            if failed {
                Err("échec".into())
            } else {
                Ok(())
            }
        });
        assert!(app.screen_needs_redraw);
        // The real terminal's alternate screen is blank after the script returns.
        terminal.backend_mut().clear().unwrap();
        assert!(!format!("{:?}", terminal.backend().buffer()).contains("MyEasyToolkit"));
        draw_app(&mut terminal, &mut app).unwrap();
        assert!(format!("{:?}", terminal.backend().buffer()).contains("MyEasyToolkit"));
        assert!(!app.screen_needs_redraw);
    }
}

#[test]
fn filter_and_descriptions_work_with_mouse_and_keyboard() {
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    let dir = tempfile::tempdir().unwrap();
    for (name, contents) in [
        ("alpha.sh", "echo ok"),
        (
            "alpha.txt",
            "Résumé\nUne ligne\nDeux lignes\nTrois lignes\nQuatre lignes\nFin",
        ),
        ("windows.ps1", ""),
        (".htaccess", "private"),
        (".htpasswd", "private"),
        ("autre.md", ""),
    ] {
        std::fs::write(dir.path().join(name), contents).unwrap();
    }
    let mut app = App::new().unwrap();
    app.interpreters = Interpreters {
        bash: Some(PathBuf::from("bash")),
        powershell: None,
    };
    app.action(Action::OpenRoot(
        Url::from_directory_path(dir.path()).unwrap(),
    ));
    assert_eq!(
        app.entries
            .iter()
            .map(|e| e.name.as_str())
            .collect::<Vec<_>>(),
        ["alpha.sh"]
    );
    for _ in 0..100 {
        app.update_descriptions();
        if app.description_text().starts_with("Résumé") {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(app.description_text().contains("Fin"));
    let screen = Rect::new(0, 0, 60, 24);
    let areas = UiAreas::new(screen);
    let mut terminal = Terminal::new(TestBackend::new(60, 24)).unwrap();
    terminal.draw(|frame| draw(frame, &mut app)).unwrap();
    key(&mut app, KeyCode::PageDown);
    terminal.draw(|frame| draw(frame, &mut app)).unwrap();
    assert!(app.description_scroll > 0);
    let wheel = MouseEvent {
        kind: MouseEventKind::ScrollUp,
        column: areas.description.x + 1,
        row: areas.description.y + 1,
        modifiers: KeyModifiers::NONE,
    };
    mouse(&mut app, wheel, screen);
    assert_eq!(app.description_scroll, 0);
    let down_button = MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: areas.description.x
            + 1
            + UnicodeWidthStr::width(" Description · Pg↑/Pg↓ · [↑] ") as u16,
        row: areas.description.y,
        modifiers: KeyModifiers::NONE,
    };
    mouse(&mut app, down_button, screen);
    assert_eq!(app.description_scroll, 3);
    let before = app.state.selected();
    mouse(&mut app, wheel, screen);
    assert_eq!(app.state.selected(), before);
    assert_eq!(app.description_scroll, 0);
    let click = MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: areas.filter.x + 2,
        row: areas.filter.y,
        modifiers: KeyModifiers::NONE,
    };
    mouse(&mut app, click, screen);
    assert!(app.show_all);
    let names: Vec<_> = app.entries.iter().map(|e| e.name.as_str()).collect();
    assert!(
        names.contains(&"alpha.txt")
            && names.contains(&"windows.ps1")
            && names.contains(&"autre.md")
    );
    assert!(!names.contains(&".htaccess") && !names.contains(&".htpasswd"));
    key(&mut app, KeyCode::Char('t'));
    assert_eq!(app.entries.len(), 1);
}

#[test]
fn description_wrap_is_bounded_and_preserves_all_text() {
    assert_eq!(wrap_description("abcde\nfin", 3), ["abc", "de", "fin"]);
    assert_eq!(wrap_description("界界", 2), ["界", "界"]);
    assert!(wrap_description("test", 0).is_empty());
}

#[test]
fn long_locations_keep_the_end_and_fit_the_available_cells() {
    let path = "https://example.com/long/chemin/界/résultat.sh";
    for width in 0..=50 {
        let value = compact_location(path, width);
        assert!(UnicodeWidthStr::width(value.as_str()) <= width);
        if width >= 20 && UnicodeWidthStr::width(path) > width {
            assert!(value.ends_with("résultat.sh"));
            assert!(value.contains('…'));
        }
    }
    assert_eq!(compact_location("court", 5), "court");
}

#[test]
fn selection_panel_adapts_to_width_and_displays_the_order() {
    let mut app = App::new().unwrap();
    app.mode = Mode::Browsing;
    for name in ["premier.sh", "second.sh"] {
        let entry = Entry {
            name: name.into(),
            url: Url::parse(&format!("https://example.com/{name}")).unwrap(),
            directory: false,
        };
        app.entries.push(entry.clone());
        app.selected_scripts.push(entry);
    }
    app.state.select(Some(0));
    let wide = UiAreas::new(Rect::new(0, 0, 110, 30));
    let narrow = UiAreas::new(Rect::new(0, 0, 60, 24));
    let panel = wide.selection.expect("wide terminal has a selection panel");
    assert!(wide.list.right() < panel.x);
    assert!(narrow.selection.is_none());
    let mut terminal = Terminal::new(TestBackend::new(110, 30)).unwrap();
    terminal.draw(|frame| draw(frame, &mut app)).unwrap();
    let buffer = terminal.backend().buffer();
    let row = |y| {
        (panel.x..panel.right())
            .map(|x| buffer[(x, y)].symbol())
            .collect::<String>()
    };
    assert!(row(panel.y + 1).contains("premier.sh"));
    assert!(row(panel.y + 2).contains("second.sh"));
    assert!(row(panel.y + 1).contains('1'));
    assert!(row(panel.y + 2).contains('2'));
    assert!(row(panel.bottom() - 4).contains("Élément actif"));
    assert!(row(panel.bottom() - 3).contains("premier.sh"));
}

#[test]
fn compact_controls_remain_clickable() {
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    let click = |x, y| MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: x,
        row: y,
        modifiers: KeyModifiers::NONE,
    };
    let screen = Rect::new(0, 0, 28, 18);
    let areas = UiAreas::new(screen);
    let mut app = App::new().unwrap();
    mouse(&mut app, click(12, areas.sources.y), screen);
    assert_eq!(app.input_source, Source::Http);
    mouse(&mut app, click(22, areas.sources.y), screen);
    assert_eq!(app.input_source, Source::Github);
    app.mode = Mode::Browsing;
    app.selected_scripts.push(Entry {
        name: "test.sh".into(),
        url: Url::parse("https://example.com/test.sh").unwrap(),
        directory: false,
    });
    mouse(&mut app, click(2, areas.batch_bar.y), screen);
    assert!(matches!(app.mode, Mode::ConfirmBatch));
    key(&mut app, KeyCode::Esc);
    mouse(&mut app, click(11, areas.batch_bar.y), screen);
    assert!(app.selected_scripts.is_empty());
    assert!(!mouse(&mut app, click(18, areas.footer.y), screen));
}

fn key(app: &mut App, code: KeyCode) {
    assert!(app.key(KeyEvent::new(code, KeyModifiers::NONE)));
}

#[test]
fn information_dialog_keeps_focus_until_dismissed() {
    let mut app = App::new().unwrap();
    app.error("Information de test".into());
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    terminal.draw(|frame| draw(frame, &mut app)).unwrap();
    let popup = popup_area(Rect::new(0, 0, 80, 24));
    assert!(
        terminal.backend().buffer()[(popup.x + 2, popup.bottom() - 2)]
            .modifier
            .contains(Modifier::REVERSED)
    );
    key(&mut app, KeyCode::Right);
    assert!(matches!(app.mode, Mode::Message));
    key(&mut app, KeyCode::Enter);
    assert!(!matches!(app.mode, Mode::Message));
}

#[test]
fn confirmation_buttons_follow_keyboard_focus_and_cancel_safely() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.sh");
    std::fs::write(&path, "exit 0").unwrap();
    let mut app = App::new().unwrap();
    app.interpreters.bash = Some(PathBuf::from("bash"));
    app.action(Action::OpenRoot(
        Url::from_directory_path(dir.path()).unwrap(),
    ));
    app.select();
    assert!(matches!(app.mode, Mode::Confirm(_)));
    assert_eq!(app.dialog_focus, 0);
    key(&mut app, KeyCode::Right);
    assert_eq!(app.dialog_focus, 1);
    assert!(matches!(app.mode, Mode::Confirm(_)));
    key(&mut app, KeyCode::Enter);
    assert!(matches!(app.mode, Mode::Browsing));
    assert!(app.batch.is_none());
}

#[test]
fn keyboard_can_reach_batch_actions_toggle_and_confirm() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("test.sh"), "exit 0").unwrap();
    let mut app = App::new().unwrap();
    app.interpreters.bash = Some(PathBuf::from("bash"));
    app.action(Action::OpenRoot(
        Url::from_directory_path(dir.path()).unwrap(),
    ));
    app.focus_sources();
    key(&mut app, KeyCode::Down);
    key(&mut app, KeyCode::Char(' '));
    key(&mut app, KeyCode::Tab);
    assert_eq!(app.focus, Focus::Controls);
    key(&mut app, KeyCode::Enter);
    assert!(matches!(app.mode, Mode::ConfirmBatch));
    key(&mut app, KeyCode::Right);
    key(&mut app, KeyCode::Enter);
    assert!(matches!(app.mode, Mode::Browsing));
    assert!(app.batch.is_none());
    key(&mut app, KeyCode::Enter);
    key(&mut app, KeyCode::Left);
    assert_eq!(app.dialog_focus, 2);
    key(&mut app, KeyCode::Char(' '));
    assert!(!app.stop_on_error);
    key(&mut app, KeyCode::Tab);
    key(&mut app, KeyCode::Enter);
    assert!(!app.batch.as_ref().unwrap().stop_on_error);
}

#[test]
fn filter_is_reachable_without_shortcuts() {
    let mut app = App::new().unwrap();
    app.mode = Mode::Browsing;
    app.focus_sources();
    key(&mut app, KeyCode::Tab);
    assert_eq!(app.focus, Focus::Filter);
    key(&mut app, KeyCode::Enter);
    assert!(app.show_all);
    key(&mut app, KeyCode::Tab);
    assert_eq!(app.focus, Focus::Contents);
}

#[test]
fn editing_current_remote_location_preserves_its_address() {
    let mut app = App::new().unwrap();
    let url = github_url("https://github.com/community-scripts/ProxmoxVE").unwrap();
    let expected = location_label(&url);
    app.current = Some(url);
    app.mode = Mode::Browsing;
    key(&mut app, KeyCode::Char('o'));
    assert!(matches!(app.mode, Mode::Url));
    assert_eq!(app.input_source, Source::Github);
    assert_eq!(app.input.text, expected);
}

#[test]
fn remote_location_can_be_edited_without_shortcuts() {
    let mut app = App::new().unwrap();
    let url = github_url("https://github.com/community-scripts/ProxmoxVE").unwrap();
    let expected = location_label(&url);
    app.current = Some(url);
    app.mode = Mode::Browsing;
    app.focus_sources();
    key(&mut app, KeyCode::Tab);
    assert_eq!(app.focus, Focus::Location);
    key(&mut app, KeyCode::Right);
    assert_eq!(app.focus, Focus::Filter);
    key(&mut app, KeyCode::Right);
    assert_eq!(app.focus, Focus::Contents);
    key(&mut app, KeyCode::BackTab);
    key(&mut app, KeyCode::BackTab);
    assert_eq!(app.focus, Focus::Location);
    key(&mut app, KeyCode::Enter);
    assert!(matches!(app.mode, Mode::Url));
    assert_eq!(app.input.text, expected);
}

#[test]
fn url_field_and_buttons_are_reachable_with_tab() {
    let mut app = App::new().unwrap();
    app.select_source(Source::Http);
    app.input.insert("example.com/");
    key(&mut app, KeyCode::Tab);
    assert_eq!(app.auth_focus, 1);
    key(&mut app, KeyCode::Tab);
    assert_eq!(app.auth_focus, 2);
    key(&mut app, KeyCode::Up);
    assert_eq!(app.auth_focus, 0);
    let before = app.input.cursor;
    key(&mut app, KeyCode::Left);
    assert!(app.input.cursor < before);
}

#[test]
fn connection_error_returns_focus_to_url_field() {
    use std::{
        io::{Read, Write},
        net::TcpListener,
        thread,
    };
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = [0; 1024];
        let _ = stream.read(&mut request).unwrap();
        stream
            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .unwrap();
    });
    let mut app = App::new().unwrap();
    app.select_source(Source::Http);
    app.input.clear();
    app.input.insert(&format!("http://{address}/missing/"));
    key(&mut app, KeyCode::Tab);
    assert_eq!(app.auth_focus, 1);
    key(&mut app, KeyCode::Enter);
    server.join().unwrap();
    assert!(matches!(app.mode, Mode::Url));
    assert_eq!(app.auth_focus, 0);
    assert!(!app.message.is_empty());
}

#[test]
fn credentials_support_keyboard_buttons_without_revealing_password() {
    let mut app = App::new().unwrap();
    let action = Action::Open(Url::parse("https://example.com/private/").unwrap());
    app.mode = Mode::Password(action, "user".into());
    app.input.insert("secret-test");
    key(&mut app, KeyCode::Tab);
    assert_eq!(app.auth_focus, 1);
    key(&mut app, KeyCode::Right);
    assert_eq!(app.auth_focus, 2);
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    terminal.draw(|frame| draw(frame, &mut app)).unwrap();
    let buffer = terminal.backend().buffer();
    assert!(!format!("{buffer:?}").contains("secret-test"));
    let popup = popup_area(Rect::new(0, 0, 80, 24));
    assert!(buffer[(popup.x + 16, popup.y + 4)]
        .modifier
        .contains(Modifier::REVERSED));
    key(&mut app, KeyCode::Enter);
    assert!(!matches!(app.mode, Mode::Password(_, _)));
    assert!(app.input.text.is_empty());
}

#[test]
fn small_dialog_has_visible_and_clickable_buttons() {
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    let mut app = App::new().unwrap();
    app.mode = Mode::Confirm(Entry {
        name: "test.sh".into(),
        url: Url::parse("https://example.com/test.sh").unwrap(),
        directory: false,
    });
    let area = Rect::new(0, 0, 24, 16);
    let popup = popup_area(area);
    let mut terminal = Terminal::new(TestBackend::new(area.width, area.height)).unwrap();
    terminal.draw(|frame| draw(frame, &mut app)).unwrap();
    let buffer = terminal.backend().buffer();
    assert!(format!("{buffer:?}").contains("[Oui] [Non]"));
    assert!(buffer[(popup.x + 2, popup.bottom() - 2)]
        .modifier
        .contains(Modifier::REVERSED));
    let click = MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: popup.x + 8,
        row: popup.bottom() - 2,
        modifiers: KeyModifiers::NONE,
    };
    mouse(&mut app, click, area);
    assert!(matches!(app.mode, Mode::Browsing));
}

#[test]
fn interface_inherits_terminal_colors_and_offers_icon_fallback() {
    use ratatui::style::Color;
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("folder")).unwrap();
    std::fs::write(dir.path().join("test.sh"), "exit 0").unwrap();
    let mut app = App::new().unwrap();
    app.interpreters.bash = Some(PathBuf::from("bash"));
    app.action(Action::OpenRoot(
        Url::from_directory_path(dir.path()).unwrap(),
    ));
    app.icons = true;
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    terminal.draw(|frame| draw(frame, &mut app)).unwrap();
    assert!(format!("{:?}", terminal.backend().buffer()).contains("📁"));
    for cell in &terminal.backend().buffer().content {
        assert_eq!(cell.fg, Color::Reset);
        assert_eq!(cell.bg, Color::Reset);
    }
    key(&mut app, KeyCode::Char('i'));
    terminal.draw(|frame| draw(frame, &mut app)).unwrap();
    assert!(format!("{:?}", terminal.backend().buffer()).contains("[D]"));
    app.mode = Mode::Username(Action::Open(Url::parse("https://example.com/").unwrap()));
    terminal.draw(|frame| draw(frame, &mut app)).unwrap();
    for cell in &terminal.backend().buffer().content {
        assert_eq!(cell.fg, Color::Reset);
        assert_eq!(cell.bg, Color::Reset);
    }
    let popup = popup_area(Rect::new(0, 0, 80, 24));
    assert!(terminal.backend().buffer()[(popup.x + 2, popup.y + 2)]
        .modifier
        .contains(Modifier::UNDERLINED));
}

#[test]
fn ordered_selection_supports_mouse_keyboard_folders_and_renumbering() {
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("sub")).unwrap();
    for name in ["a.sh", "b.sh", "other.txt"] {
        std::fs::write(dir.path().join(name), "").unwrap();
    }
    std::fs::write(dir.path().join("sub/c.ps1"), "").unwrap();
    let mut app = App::new().unwrap();
    app.interpreters.bash = Some(PathBuf::from("bash"));
    app.action(Action::OpenRoot(
        Url::from_directory_path(dir.path()).unwrap(),
    ));
    let screen = Rect::new(0, 0, 80, 24);
    let areas = UiAreas::new(screen);
    let click = |x, y| MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: x,
        row: y,
        modifiers: KeyModifiers::NONE,
    };
    // Listing puts the folder before the files. Select b first with the mouse, then a with space.
    mouse(&mut app, click(areas.list.x + 3, areas.list.y + 3), screen);
    app.state.select(Some(1));
    key(&mut app, KeyCode::Char(' '));
    assert_eq!(
        app.selected_scripts
            .iter()
            .map(|e| e.name.as_str())
            .collect::<Vec<_>>(),
        ["b.sh", "a.sh"]
    );
    key(&mut app, KeyCode::Char(' '));
    key(&mut app, KeyCode::Char(' '));
    assert_eq!(
        app.selected_scripts
            .iter()
            .map(|e| e.name.as_str())
            .collect::<Vec<_>>(),
        ["b.sh", "a.sh"]
    );
    app.state.select(Some(0));
    key(&mut app, KeyCode::Enter);
    if app.interpreters.powershell.is_none() {
        key(&mut app, KeyCode::Char('t'));
    }
    key(&mut app, KeyCode::Char(' '));
    assert_eq!(
        app.selected_scripts
            .iter()
            .map(|e| e.name.as_str())
            .collect::<Vec<_>>(),
        ["b.sh", "a.sh", "c.ps1"]
    );
    app.parent();
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    terminal.draw(|frame| draw(frame, &mut app)).unwrap();
    let content = format!("{:?}", terminal.backend().buffer());
    assert!(content.contains("[ 1]"));
    assert!(content.contains("[ 2]"));
    mouse(
        &mut app,
        click(areas.batch_bar.x + 2, areas.batch_bar.y),
        screen,
    );
    assert!(matches!(app.mode, Mode::ConfirmBatch));
    let popup = batch_popup_area(screen);
    mouse(&mut app, click(popup.x + 3, popup.bottom() - 4), screen);
    assert!(!app.stop_on_error);
    mouse(&mut app, click(popup.x + 14, popup.bottom() - 2), screen);
    assert!(matches!(app.mode, Mode::Browsing));
    assert!(app.batch.is_none());
    mouse(
        &mut app,
        click(areas.batch_bar.x + 2, areas.batch_bar.y),
        screen,
    );
    mouse(&mut app, click(popup.x + 3, popup.bottom() - 2), screen);
    assert!(app.batch.is_some());
    assert!(!app.batch.as_ref().unwrap().stop_on_error);
    app.batch = None;
    mouse(
        &mut app,
        click(areas.batch_bar.x + 13, areas.batch_bar.y),
        screen,
    );
    assert!(app.selected_scripts.is_empty());
}

#[cfg(unix)]
#[test]
fn batch_executes_in_order_and_respects_nonzero_exit_and_launch_errors() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("order");
    let mut entries = Vec::new();
    for (name, body) in [
        ("first.sh", "printf A; exit 7"),
        ("second.sh", "printf B; exit 0"),
        ("third.sh", "printf C; exit 0"),
    ] {
        let path = dir.path().join(name);
        std::fs::write(&path, format!("{{ {body}; }} >> '{}'", log.display())).unwrap();
        entries.push(Entry {
            name: name.into(),
            url: Url::from_file_path(path).unwrap(),
            directory: false,
        });
    }
    for (stop, expected) in [(true, "A"), (false, "ABC")] {
        let _ = std::fs::remove_file(&log);
        let mut app = App::new().unwrap();
        app.selected_scripts = entries.clone();
        app.stop_on_error = stop;
        app.start_batch();
        while app.batch.is_some() {
            app.advance_batch_with(&mut |entry, data, _, _| execute_script(entry, data));
        }
        assert_eq!(std::fs::read_to_string(&log).unwrap(), expected);
        assert!(app.message.contains("1 échec(s)"));
        assert!(matches!(app.mode, Mode::Message));
    }
    std::fs::remove_file(dir.path().join("first.sh")).unwrap();
    let mut app = App::new().unwrap();
    app.selected_scripts = entries;
    app.start_batch();
    app.advance_batch_with(&mut |entry, data, _, _| execute_script(entry, data));
    assert!(app.batch.is_none());
    assert!(app.message.contains("2 script(s) non lancé(s)"));
}

#[test]
fn batch_pauses_for_authentication_and_resumes_same_script() {
    use std::{
        io::{Read, Write},
        net::TcpListener,
        thread,
    };
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = Url::parse(&format!(
        "http://{}/private/test.sh",
        listener.local_addr().unwrap()
    ))
    .unwrap();
    let server = thread::spawn(move || {
        for i in 0..2 {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0; 2048];
            let len = stream.read(&mut request).unwrap();
            if i == 1 {
                assert!(String::from_utf8_lossy(&request[..len])
                    .to_ascii_lowercase()
                    .contains("authorization: basic "));
            }
            let response = if i == 0 {
                "HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            } else {
                "HTTP/1.1 200 OK\r\nContent-Length: 6\r\nConnection: close\r\n\r\nexit 0"
            };
            stream.write_all(response.as_bytes()).unwrap();
        }
    });
    let entry = Entry {
        name: "test.sh".into(),
        url: url.clone(),
        directory: false,
    };
    let mut app = App::new().unwrap();
    app.selected_scripts.push(entry.clone());
    app.start_batch();
    app.advance_batch_with(&mut |_, _, _, _| panic!("must not execute before authentication"));
    assert!(matches!(app.mode, Mode::Username(Action::RunBatch(_))));
    assert_eq!(app.batch.as_ref().unwrap().next, 0);
    app.repo
        .authenticate(url.join("./").unwrap(), "user".into(), "pass".into());
    let mut called = false;
    app.action_with_runner(Action::RunBatch(entry), &mut |_, data, wait, _| {
        called = true;
        assert_eq!(data, b"exit 0");
        assert!(wait);
        Ok(())
    });
    server.join().unwrap();
    assert!(called);
    assert!(app.batch.is_none());
    assert!(app.message.contains("0 échec(s)"));
}

#[test]
fn canceling_authentication_stops_batch_but_keeps_selection() {
    let entry = Entry {
        name: "test.sh".into(),
        url: Url::parse("https://example.com/private/test.sh").unwrap(),
        directory: false,
    };
    let mut app = App::new().unwrap();
    app.selected_scripts.push(entry.clone());
    app.start_batch();
    app.mode = Mode::Username(Action::RunBatch(entry));
    key(&mut app, KeyCode::Esc);
    assert!(app.batch.is_none());
    assert_eq!(app.selected_scripts.len(), 1);
    assert!(matches!(app.mode, Mode::Message));
}

#[test]
fn download_failure_obeys_the_batch_error_policy() {
    use std::{
        io::{Read, Write},
        net::TcpListener,
        thread,
    };
    for stop in [true, false] {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let remote = Url::parse(&format!(
            "http://{}/missing.sh",
            listener.local_addr().unwrap()
        ))
        .unwrap();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0; 1024];
            let _ = stream.read(&mut request).unwrap();
            stream
                .write_all(
                    b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                )
                .unwrap();
        });
        let local = tempfile::tempdir().unwrap();
        let mut app = App::new().unwrap();
        app.selected_scripts = vec![
            Entry {
                name: "missing.sh".into(),
                url: remote,
                directory: false,
            },
            Entry {
                name: "next.sh".into(),
                url: Url::from_file_path(local.path().join("next.sh")).unwrap(),
                directory: false,
            },
        ];
        app.stop_on_error = stop;
        app.start_batch();
        let mut runs = 0;
        while app.batch.is_some() {
            app.advance_batch_with(&mut |_, _, _, _| {
                runs += 1;
                Ok(())
            });
        }
        server.join().unwrap();
        assert_eq!(runs, usize::from(!stop));
        assert!(app.message.contains("1 échec(s)"));
    }
}
#[test]
fn invalid_address_remains_editable_and_error_disappears_after_edit() {
    let mut app = App::new().unwrap();
    app.input.insert("https://user:password@example.com/");
    app.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    assert!(matches!(app.mode, Mode::Url));
    assert!(!app.message.is_empty());
    assert!(app.input.text.contains("user:password"));
    app.key(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));
    assert!(app.message.is_empty());
}

#[test]
fn mouse_selects_sources_edits_address_and_opens_local_folders() {
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    let click = |x, y| MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: x,
        row: y,
        modifiers: KeyModifiers::NONE,
    };
    let screen = Rect::new(0, 0, 80, 24);
    let areas = UiAreas::new(screen);
    let mut app = App::new().unwrap();
    let (_, _, _, sources) = source_layout(areas.sources);
    mouse(&mut app, click(sources[1].x, areas.sources.y), screen);
    assert!(matches!(app.mode, Mode::Url));
    assert_eq!(app.input.text, "https://");
    mouse(&mut app, click(5, areas.location.y + 1), screen);
    assert_eq!(app.input.cursor, 4);
    app.key(KeyEvent::new(KeyCode::Delete, KeyModifiers::NONE));
    assert_eq!(app.input.text, "http://");
    mouse(&mut app, click(sources[2].x, areas.sources.y), screen);
    assert_eq!(app.input_source, Source::Github);
    assert_eq!(app.input.text, "https://github.com/");

    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("child")).unwrap();
    app.action(Action::OpenRoot(
        Url::from_directory_path(dir.path()).unwrap(),
    ));
    mouse(&mut app, click(3, areas.list.y + 1), screen);
    assert_eq!(
        app.current.unwrap().to_file_path().unwrap(),
        dir.path().join("child")
    );
}

#[test]
fn mouse_can_open_a_source_go_back_submit_an_address_and_quit() {
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    use std::{
        io::{Read, Write},
        net::TcpListener,
        thread,
    };
    let click = |x, y| MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: x,
        row: y,
        modifiers: KeyModifiers::NONE,
    };
    let screen = Rect::new(0, 0, 80, 24);
    let areas = UiAreas::new(screen);
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("child")).unwrap();
    let mut app = App::new().unwrap();
    app.interpreters.bash = Some(PathBuf::from("bash"));
    app.action(Action::OpenRoot(
        Url::from_directory_path(dir.path()).unwrap(),
    ));
    assert!(mouse(&mut app, click(3, areas.list.y + 1), screen));
    assert!(mouse(&mut app, click(2, areas.footer.y), screen));
    assert_eq!(
        app.current.as_ref().unwrap().to_file_path().unwrap(),
        dir.path()
    );
    let (_, _, _, sources) = source_layout(areas.sources);
    assert!(mouse(
        &mut app,
        click(sources[1].x, areas.sources.y),
        screen
    ));
    assert_eq!(app.input.text, "https://");
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = [0; 2048];
        let _ = stream.read(&mut request);
        let body = "<a href=\"script.sh\">script.sh</a>";
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        )
        .unwrap();
    });
    app.input.clear();
    app.input.insert(&format!("http://{address}/"));
    assert!(mouse(&mut app, click(2, areas.footer.y), screen));
    server.join().unwrap();
    assert!(matches!(app.mode, Mode::Browsing));
    assert_eq!(app.entries[0].name, "script.sh");
    assert!(!mouse(&mut app, click(26, areas.footer.y), screen));
}

#[test]
fn selecting_a_script_requires_confirmation_and_mouse_can_cancel() {
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("test.sh"), "exit 0").unwrap();
    let mut app = App::new().unwrap();
    app.interpreters.bash = Some(PathBuf::from("bash"));
    app.action(Action::OpenRoot(
        Url::from_directory_path(dir.path()).unwrap(),
    ));
    app.select();
    assert!(matches!(app.mode, Mode::Confirm(_)));
    let screen = Rect::new(0, 0, 80, 24);
    let popup = popup_area(screen);
    mouse(
        &mut app,
        MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: popup.x + 15,
            row: popup.bottom() - 2,
            modifiers: KeyModifiers::NONE,
        },
        screen,
    );
    assert!(matches!(app.mode, Mode::Browsing));
}

#[test]
fn prompts_render_on_normal_and_small_terminals_without_revealing_password() {
    for (width, height) in [(80, 24), (32, 12), (8, 4)] {
        let mut app = App::new().unwrap();
        app.mode = Mode::Password(
            Action::OpenRoot(Url::parse("https://example.com/").unwrap()),
            "alice".into(),
        );
        app.input.insert("secret");
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| draw(frame, &mut app)).unwrap();
        let content = format!("{:?}", terminal.backend().buffer());
        assert!(!content.contains("secret"));
    }
}
