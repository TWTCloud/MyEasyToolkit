use crate::{
    app::{Action, App, Focus, Mode},
    location::{source_for, Source, SOURCES},
    script::is_script,
    view::{batch_popup_area, dialog_buttons, popup_area, source_layout, UiAreas},
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseEventKind};
use ratatui::layout::Rect;
use unicode_width::UnicodeWidthStr;

fn contains(area: Rect, x: u16, y: u16) -> bool {
    x >= area.x && x < area.right() && y >= area.y && y < area.bottom()
}

pub fn mouse(app: &mut App, mouse: crossterm::event::MouseEvent, area: Rect) -> bool {
    let areas = UiAreas::new(area);
    match mouse.kind {
        MouseEventKind::ScrollDown if matches!(app.mode, Mode::ConfirmBatch) => {
            app.key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        }
        MouseEventKind::ScrollUp if matches!(app.mode, Mode::ConfirmBatch) => {
            app.key(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE));
        }
        MouseEventKind::ScrollDown
            if matches!(app.mode, Mode::Browsing)
                && contains(areas.description, mouse.column, mouse.row) =>
        {
            app.description_scroll = app.description_scroll.saturating_add(3)
        }
        MouseEventKind::ScrollUp
            if matches!(app.mode, Mode::Browsing)
                && contains(areas.description, mouse.column, mouse.row) =>
        {
            app.description_scroll = app.description_scroll.saturating_sub(3)
        }
        MouseEventKind::ScrollDown if matches!(app.mode, Mode::Browsing) => {
            app.focus_contents();
            app.move_selection(1);
        }
        MouseEventKind::ScrollUp if matches!(app.mode, Mode::Browsing) => {
            app.focus_contents();
            app.move_selection(-1);
        }
        MouseEventKind::Down(crossterm::event::MouseButton::Left) => {
            let x = mouse.column;
            let y = mouse.row;
            if matches!(app.mode, Mode::Browsing)
                && y == areas.filter.y
                && x > areas.filter.x
                && x < areas.filter.x.saturating_add(11).min(areas.filter.right())
            {
                app.focus = Focus::Filter;
                app.toggle_filter();
            } else if matches!(app.mode, Mode::Browsing)
                && y == areas.description.y
                && areas.description.width >= 22
            {
                let title = if areas.description.width >= 44 {
                    " Description · Pg↑/Pg↓ · [↑] [↓] "
                } else {
                    " Description [↑] [↓] "
                };
                let up = UnicodeWidthStr::width(title.split("[↑]").next().unwrap_or("")) as u16;
                let relative = x.saturating_sub(areas.description.x + 1);
                if relative >= up && relative < up + 3 {
                    app.description_scroll = app.description_scroll.saturating_sub(3);
                } else if relative >= up + 4 && relative < up + 7 {
                    app.description_scroll = app.description_scroll.saturating_add(3);
                }
            } else if matches!(app.mode, Mode::Browsing)
                && areas.batch_bar.height > 0
                && y == areas.batch_bar.y
            {
                let col = x.saturating_sub(areas.batch_bar.x);
                if areas.batch_bar.width < 38 && (1..=8).contains(&col) {
                    app.confirm_batch();
                } else if areas.batch_bar.width < 38 && (10..=16).contains(&col) {
                    app.selected_scripts.clear();
                } else if areas.batch_bar.width >= 38 && (1..=10).contains(&col) {
                    app.confirm_batch();
                } else if areas.batch_bar.width >= 38 && (12..=20).contains(&col) {
                    app.selected_scripts.clear();
                }
            } else if matches!(app.mode, Mode::Browsing)
                && areas.batch_bar.height > 1
                && y == areas.batch_bar.y + 1
                && x > areas.batch_bar.x
                && x < areas
                    .batch_bar
                    .right()
                    .min(areas.batch_bar.x.saturating_add(27))
            {
                app.stop_on_error = !app.stop_on_error;
            } else if matches!(app.mode, Mode::Browsing | Mode::Url)
                && areas.footer.height > 0
                && y == areas.footer.y
                && x >= areas.footer.x
            {
                let col = x - areas.footer.x;
                if matches!(app.mode, Mode::Url) {
                    if areas.footer.width < 20 {
                        if (1..=4).contains(&col) {
                            app.auth_focus = 1;
                            return app.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
                        }
                        if (6..=14).contains(&col) {
                            return app.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
                        }
                    } else {
                        if (1..=8).contains(&col) {
                            app.auth_focus = 1;
                            return app.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
                        }
                        if (11..=19).contains(&col) {
                            return app.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
                        }
                    }
                } else if areas.footer.width < 34 {
                    if (1..=8).contains(&col) {
                        app.parent();
                    } else if (10..=14).contains(&col) {
                        if let Some(url) = app.current.clone() {
                            app.action(Action::Open(url));
                        }
                    } else if (16..=24).contains(&col) {
                        return false;
                    }
                } else if (1..=8).contains(&col) {
                    app.parent();
                } else if (11..=22).contains(&col) {
                    if let Some(url) = app.current.clone() {
                        app.action(Action::Open(url));
                    }
                } else if (25..=33).contains(&col) {
                    return false;
                }
            } else if matches!(app.mode, Mode::Browsing | Mode::Url)
                && contains(areas.sources, x, y)
            {
                let (_, _, _, bounds) = source_layout(areas.sources);
                if let Some(index) = bounds.iter().position(|area| contains(*area, x, y)) {
                    app.select_source(SOURCES[index]);
                }
            } else if matches!(app.mode, Mode::Url)
                && areas.location.width > 2
                && y == areas.location.y + 1
                && x > areas.location.x
                && x < areas.location.right() - 1
            {
                app.auth_focus = 0;
                app.input.click(
                    (areas.location.width - 2) as usize,
                    (x - areas.location.x - 1) as usize,
                    false,
                );
            } else if matches!(app.mode, Mode::Browsing) && contains(areas.location, x, y) {
                if app
                    .current
                    .as_ref()
                    .is_some_and(|url| source_for(url) != Source::Local)
                {
                    app.edit_location();
                }
            } else if matches!(app.mode, Mode::Browsing)
                && x > areas.list.x
                && x < areas.list.right().saturating_sub(1)
                && y > areas.list.y
                && y < areas.list.bottom().saturating_sub(1)
            {
                let index = app.state.offset() + usize::from(y - areas.list.y - 1);
                if index < app.entries.len() {
                    app.focus_contents();
                    let already_focused = app.state.selected() == Some(index);
                    app.state.select(Some(index));
                    if x >= areas.list.x + 2
                        && x <= areas.list.x + 6
                        && is_script(&app.entries[index])
                    {
                        app.toggle_script();
                    } else if app.entries[index].directory || already_focused {
                        app.select();
                    }
                }
            } else if matches!(app.mode, Mode::Username(_) | Mode::Password(_, _)) {
                let popup = popup_area(area);
                if popup.width > 4
                    && popup.height >= 4
                    && y == popup.y + 2
                    && x >= popup.x + 2
                    && x < popup.right() - 2
                {
                    app.auth_focus = 0;
                    app.input.click(
                        (popup.width - 4) as usize,
                        (x - popup.x - 2) as usize,
                        matches!(app.mode, Mode::Password(_, _)),
                    );
                } else if popup.width > 4 && popup.height >= 6 && y == popup.y + 4 {
                    let (primary, cancel, gap) = dialog_buttons(popup.width, true);
                    let start = popup.x + 2;
                    let cancel_start = start
                        + UnicodeWidthStr::width(primary) as u16
                        + UnicodeWidthStr::width(gap) as u16;
                    if x >= start && x < start + UnicodeWidthStr::width(primary) as u16 {
                        app.auth_focus = 1;
                        app.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
                    } else if x >= cancel_start
                        && x < cancel_start + UnicodeWidthStr::width(cancel) as u16
                    {
                        return app.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
                    }
                }
            } else if matches!(app.mode, Mode::ConfirmBatch) {
                let popup = batch_popup_area(area);
                if popup.width > 4
                    && popup.height >= 6
                    && y == popup.bottom() - 4
                    && x >= popup.x + 2
                    && x < popup.right() - 2
                {
                    app.dialog_focus = 2;
                    app.stop_on_error = !app.stop_on_error;
                } else if popup.width > 4 && popup.height >= 6 && y == popup.bottom() - 2 {
                    let (primary, cancel, _) = dialog_buttons(popup.width, false);
                    let gap = " ";
                    let start = popup.x + 2;
                    let cancel_start = start
                        + UnicodeWidthStr::width(primary) as u16
                        + UnicodeWidthStr::width(gap) as u16;
                    if x >= start && x < start + UnicodeWidthStr::width(primary) as u16 {
                        app.start_batch();
                    } else if x >= cancel_start
                        && x < cancel_start + UnicodeWidthStr::width(cancel) as u16
                    {
                        app.mode = Mode::Browsing;
                    }
                }
            } else if matches!(app.mode, Mode::Confirm(_)) {
                let popup = popup_area(area);
                if popup.width > 4 && popup.height >= 5 && y == popup.bottom() - 2 {
                    let (primary, cancel, gap) = dialog_buttons(popup.width, false);
                    let start = popup.x + 2;
                    let cancel_start = start
                        + UnicodeWidthStr::width(primary) as u16
                        + UnicodeWidthStr::width(gap) as u16;
                    if x >= start && x < start + UnicodeWidthStr::width(primary) as u16 {
                        app.key(KeyEvent::new(KeyCode::Char('o'), KeyModifiers::NONE));
                    } else if x >= cancel_start
                        && x < cancel_start + UnicodeWidthStr::width(cancel) as u16
                    {
                        app.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
                    }
                }
            } else if matches!(app.mode, Mode::Message) {
                app.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
            }
        }
        _ => {}
    }
    true
}
