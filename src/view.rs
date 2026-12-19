//! Main screen. The list takes what the other zones leave: one row each, no frame.
use crate::{
    app::{App, Focus, Row, Scope, Tone},
    cells::{compact_location, truncate, width},
    code::{tokens, Line, Reader, Token},
    dialogs,
    keys::{actions, keys, Command},
    location::SOURCES,
    mouse::Target,
    paint::{key_label, piece, pieces_width, styled, Painter, Piece},
    script::{shell, Shell},
    texts::t,
    theme::Theme,
};
use crossterm::event::KeyCode;
use ratatui::{
    layout::Rect,
    style::{Modifier, Style},
    Frame,
};
use std::time::Duration;

/// Below this width the list keeps the whole screen; Enter shows the same page in full.
const PREVIEW_MIN_WIDTH: u16 = 100;
/// Below this width the typed text matters more than where it is searched.
const WIDE_COUNT_MIN_WIDTH: u16 = 60;
/// A quick answer should not make the list blink.
const LOADING_DELAY: Duration = Duration::from_millis(200);

#[derive(Debug, Default)]
struct Areas {
    header: Rect,
    path: Rect,
    search: Rect,
    rule: Rect,
    list: Rect,
    separator: Rect,
    preview: Rect,
    status: Rect,
    actions: Rect,
}

impl Areas {
    fn new(area: Rect, compact: bool) -> Self {
        let mut top = area.y;
        let mut bottom = area.bottom();
        let row = |y| Rect::new(area.x, y, area.width, 1);
        let mut areas = Self::default();
        // Small windows give up the least useful rows first.
        if area.height >= 2 {
            bottom -= 1;
            areas.actions = row(bottom);
        }
        if area.height >= 8 {
            bottom -= 1;
            areas.status = row(bottom);
        }
        for (minimum, place) in [
            (4, &mut areas.header),
            (5, &mut areas.path),
            (6, &mut areas.search),
        ] {
            if area.height >= minimum {
                *place = row(top);
                top += 1;
            }
        }
        if !compact && area.height >= 12 {
            areas.rule = row(top);
            top += 1;
        }
        areas.list = Rect::new(area.x, top, area.width, bottom.saturating_sub(top));
        if !compact && area.width >= PREVIEW_MIN_WIDTH {
            let preview = area.width * 9 / 20;
            areas.list.width = area.width - preview - 1;
            areas.separator = Rect::new(areas.list.right(), top, 1, areas.list.height);
            areas.preview = Rect::new(
                areas.separator.right() + 1,
                top,
                preview - 1,
                areas.list.height,
            );
        }
        areas
    }
}

pub fn draw(frame: &mut Frame, app: &mut App) {
    let areas = Areas::new(frame.area(), app.theme.compact);
    let mut painter = Painter::new(frame, app.theme);
    draw_header(&mut painter, app, areas.header);
    draw_path(&mut painter, app, areas.path);
    draw_search(&mut painter, app, areas.search);
    draw_rules(&mut painter, &areas);
    draw_list(&mut painter, app, areas.list);
    draw_preview(&mut painter, app, areas.preview);
    draw_status(&mut painter, app, &areas);
    draw_actions(&mut painter, app, areas.actions);
    dialogs::draw(&mut painter, app);
    painter.underline_hovered(app.hover);
    app.zones = painter.zones;
}

fn draw_header(painter: &mut Painter, app: &App, area: Rect) {
    let theme = painter.theme;
    let t = t();
    let mut brand = Vec::new();
    if area.width >= 26 {
        brand.push(piece(" ", Style::new()));
    }
    if area.width >= 50 {
        brand.push(piece("MyEasyToolkit    ", theme.accent()));
    }
    let gap = if area.width >= 42 { 3 } else { 1 };
    let mut rest = painter.line(area, brand);
    for (index, source) in SOURCES.into_iter().enumerate() {
        let focused = app.focus == Focus::Sources && app.focus_index == index;
        let mut parts = painter.shortcut(
            &key_label(keys(Command::Source(source))[0]),
            (t.source)(source),
            focused,
        );
        if app.active_source() == source && !focused {
            parts[2].style = theme.strong().add_modifier(Modifier::UNDERLINED);
        }
        rest = painter.group(rest, parts, Target::Source(source));
        if index + 1 < SOURCES.len() {
            rest = shift(rest, gap);
        }
    }
    let focused = app.focus == Focus::Sources && app.focus_index == SOURCES.len();
    let key = key_label(keys(Command::SavedSources)[0]);
    let label = (t.command)(Command::SavedSources);
    if usize::from(rest.width) >= width(&key) + width(label) + 1 + usize::from(gap) {
        let parts = painter.shortcut(&key, label, focused);
        rest = painter.group(shift(rest, gap), parts, Target::SavedSources);
    } else {
        let style = if focused {
            theme.focused()
        } else {
            theme.accent()
        };
        let gap = gap.min(rest.width.saturating_sub(1));
        rest = painter.line(
            shift(rest, gap),
            vec![piece("*", style).on(Target::SavedSources)],
        );
    }
    let version = piece(concat!("v", env!("CARGO_PKG_VERSION"), " "), theme.dim());
    painter.split_line(rest, Vec::new(), vec![version]);
}

/// What remains of a row after `cells` empty cells.
fn shift(area: Rect, cells: u16) -> Rect {
    let cells = cells.min(area.width);
    Rect::new(area.x + cells, area.y, area.width - cells, area.height)
}

fn draw_path(painter: &mut Painter, app: &App, area: Rect) {
    let theme = painter.theme;
    let crumbs = app.crumbs();
    let Some(last) = crumbs.len().checked_sub(1) else {
        return;
    };
    let focus = (app.focus == Focus::Path).then(|| app.focus_index.min(last));
    let separator = theme.crumb_separator();
    let available = usize::from(area.width).saturating_sub(2);
    // Keep the first segment and as many of the last ones as possible.
    let cost = |index: usize| width(separator) + width(&crumbs[index].label);
    let mut used = width(&crumbs[0].label);
    let mut start = crumbs.len();
    while start > 1 && used + cost(start - 1) + width(separator) < available {
        start -= 1;
        used += cost(start);
    }
    if start == 2 && used + cost(1) <= available {
        start = 1;
    }
    if let Some(focused) = focus.filter(|index| (1..start).contains(index)) {
        start = focused;
    }
    let mut pieces = vec![piece(" ", Style::new())];
    let mut push = |index: usize, room: usize| {
        let style = if focus == Some(index) {
            theme.focused()
        } else if index == last {
            theme.strong()
        } else {
            Style::new()
        };
        pieces.push(
            piece(compact_location(&crumbs[index].label, room), style)
                .on(Target::Crumb(crumbs[index].url.clone())),
        );
        if index != last {
            pieces.push(piece(separator, theme.dim()));
            if index == 0 && start > 1 && start <= last {
                pieces.push(piece("…", theme.dim()));
                pieces.push(piece(separator, theme.dim()));
            }
        }
    };
    if start > last && last > 0 {
        // Not even the current folder fits beside the first segment.
        push(last, available);
    } else {
        push(0, available);
        for index in start.max(1)..=last {
            push(index, available);
        }
    }
    painter.line(area, pieces);
}

fn draw_search(painter: &mut Painter, app: &App, area: Rect) {
    if area.is_empty() {
        return;
    }
    let theme = painter.theme;
    let t = t();
    let total = app
        .rows
        .iter()
        .filter(|row| matches!(row, Row::Entry(_)))
        .count();
    let searching = !app.query.text.is_empty();
    let counter = if app.current.is_none() {
        String::new()
    } else if searching && app.wide.is_some() && area.width >= WIDE_COUNT_MIN_WIDTH {
        format!("{} {}", (t.search_count)(total), (t.scope)(app.scope()))
    } else if searching {
        (t.search_count)(total)
    } else {
        let before = usize::from(app.rows.first() == Some(&Row::Parent));
        match (app.cursor + 1).checked_sub(before) {
            Some(position) if position > 0 && total > 0 => format!("{position}/{total}"),
            _ => total.to_string(),
        }
    };
    let counter_width = (width(&counter) + 2) as u16;
    if area.width > counter_width + 12 {
        let place = Rect::new(area.right() - counter_width, area.y, counter_width, 1);
        painter.line(place, vec![piece(format!(" {counter} "), theme.dim())]);
    }
    let key = key_label(keys(Command::Search)[0]);
    painter.line(
        area,
        vec![
            piece(" ", Style::new()),
            piece(key, theme.accent()).on(Target::Search),
        ],
    );
    let field = Rect::new(
        area.x + 3,
        area.y,
        area.width.saturating_sub(3 + counter_width),
        1,
    )
    .intersection(area);
    if field.is_empty() {
        return;
    }
    let focused = app.focus == Focus::Search && app.overlays.is_empty();
    let (text, caret) = app.query.visible(field.width.into(), false);
    if searching {
        painter.line(field, vec![piece(text, theme.strong())]);
    } else {
        let placeholder = truncate(&(t.search_placeholder)(total), field.width.into());
        painter.line(field, vec![piece(placeholder, theme.dim())]);
    }
    if focused {
        painter.fill(field, Style::new().add_modifier(Modifier::UNDERLINED));
        painter
            .frame
            .set_cursor_position((field.x + caret as u16, field.y));
    }
    painter.zones.add(field, Target::Search);
}

fn draw_rules(painter: &mut Painter, areas: &Areas) {
    let theme = painter.theme;
    painter.rule(areas.rule);
    if areas.separator.is_empty() {
        return;
    }
    if !areas.rule.is_empty() {
        let junction = Rect::new(areas.separator.x, areas.rule.y, 1, 1);
        painter.line(junction, vec![piece(theme.junction(), theme.dim())]);
    }
    for y in areas.separator.y..areas.separator.bottom() {
        painter.line(
            Rect::new(areas.separator.x, y, 1, 1),
            vec![piece(theme.border().vertical_left, theme.dim())],
        );
    }
}

/// Width of the check box: ` [ ]`, ` [1]`, `[12]`.
const CHECK_WIDTH: u16 = 4;

fn check_mark(order: Option<usize>) -> String {
    match order {
        None => " [ ]".into(),
        Some(order @ ..10) => format!(" [{order}]"),
        Some(order @ ..100) => format!("[{order}]"),
        Some(order) => format!("{order:>4}"),
    }
}

fn draw_list(painter: &mut Painter, app: &mut App, area: Rect) {
    app.page = usize::from(area.height).max(1);
    if area.is_empty() {
        return;
    }
    if let Some(loading) = &app.loading {
        if loading.started.elapsed() >= LOADING_DELAY && app.overlays.is_empty() {
            let line = loading_line(painter.theme, app);
            let place = Rect::new(area.x + 1, area.y, area.width.saturating_sub(1), 1);
            painter.line(place, line);
            return;
        }
    }
    let listed = app.rows.iter().any(|row| matches!(row, Row::Entry(_)));
    if !listed && app.current.is_some() {
        draw_empty_list(painter, app, area);
    }
    let overflow = app.rows.len() > app.page;
    app.offset = app
        .offset
        .min(app.cursor)
        .max((app.cursor + 1).saturating_sub(app.page))
        .min(app.rows.len().saturating_sub(app.page));
    let row_width = area.width.saturating_sub(if overflow { 2 } else { 1 });
    let theme = painter.theme;
    let prefix = usize::from(CHECK_WIDTH) + 1 + theme.glyph_width() + 1;
    let room = usize::from(row_width).saturating_sub(prefix);
    let has_summaries = row_width >= 55
        && app.wide.is_none()
        && app
            .rows
            .iter()
            .any(|row| matches!(row, Row::Entry(i) if app.summary(&app.entries[*i]).is_some()));
    let name_width = if has_summaries {
        app.rows
            .iter()
            .filter_map(|row| match row {
                Row::Entry(index) => Some(width(&app.entries[*index].name) + 1),
                Row::Parent | Row::SearchFurther => None,
            })
            .max()
            .unwrap_or(0)
            .min(room * 2 / 5)
    } else {
        room
    };
    let active = matches!(app.focus, Focus::List | Focus::Search);
    for (line, index) in (app.offset..app.rows.len()).take(app.page).enumerate() {
        let place = Rect::new(area.x, area.y + line as u16, row_width, 1);
        let highlighted = index == app.cursor;
        let highlight = if active {
            theme.focused()
        } else {
            theme.strong().add_modifier(Modifier::UNDERLINED)
        };
        // A single style on the highlighted row: colors reversed one by one are unreadable.
        let style = |normal: Style| if highlighted { highlight } else { normal };
        let mut pieces = Vec::new();
        let mut check = None;
        match app.rows[index] {
            Row::Parent => {
                pieces.push(piece(
                    " ".repeat(prefix - 1 - theme.glyph_width()),
                    style(Style::new()),
                ));
                pieces.push(piece(theme.parent_glyph(), style(theme.folder())));
                pieces.push(piece(" ..", style(theme.folder())));
                pieces.push(piece(
                    format!("   {}", t().parent_folder),
                    style(theme.dim()),
                ));
            }
            Row::SearchFurther => {
                let query = app.query.text.trim();
                let further = app.further().unwrap_or(Scope::Folder);
                pieces.push(piece(
                    " ".repeat(prefix - 1 - theme.glyph_width()),
                    style(Style::new()),
                ));
                pieces.push(piece(
                    format!("{:<1$}", "/", theme.glyph_width()),
                    style(theme.accent()),
                ));
                let label = format!(" {}", (t().search_further)(query, further));
                pieces.push(piece(truncate(&label, room + 1), style(Style::new())));
            }
            Row::Entry(entry_index) => {
                let entry = &app.entries[entry_index];
                let order = app.selection.iter().position(|item| item.url == entry.url);
                let kind = shell(entry);
                let mark = if kind.is_some() {
                    check = Some(Target::Check(index));
                    check_mark(order.map(|order| order + 1))
                } else {
                    " ".repeat(CHECK_WIDTH.into())
                };
                let mark_style = match order {
                    Some(_) => theme.checked(),
                    None => theme.dim(),
                };
                pieces.push(piece(mark, style(mark_style)));
                pieces.push(piece(" ", style(Style::new())));
                let (glyph, glyph_style, name_style) = if entry.directory {
                    (theme.folder_glyph(), theme.folder(), theme.folder())
                } else if kind.is_some() {
                    let name_style = if order.is_some() {
                        theme.checked()
                    } else {
                        Style::new()
                    };
                    (theme.file_glyph(kind), theme.script(), name_style)
                } else {
                    (theme.file_glyph(None), theme.dim(), theme.dim())
                };
                pieces.push(piece(glyph, style(glyph_style)));
                pieces.push(piece(" ", style(Style::new())));
                let mut name = app.label(entry_index).trim_end_matches('/').to_owned();
                if entry.directory {
                    name.push('/');
                }
                let name = if app.wide.is_some() {
                    compact_location(&name, name_width)
                } else {
                    truncate(&name, name_width)
                };
                let used = width(&name);
                if highlighted {
                    pieces.push(piece(name, highlight));
                } else {
                    pieces.extend(matched_name(app, &name, name_style, theme));
                }
                if has_summaries {
                    if let Some(summary) = app.summary(entry) {
                        pieces.push(piece(
                            " ".repeat(name_width.saturating_sub(used) + 2),
                            style(Style::new()),
                        ));
                        pieces.push(piece(
                            truncate(summary, room.saturating_sub(name_width + 2)),
                            style(theme.dim()),
                        ));
                    }
                }
            }
        }
        if highlighted {
            let rest = usize::from(row_width).saturating_sub(pieces_width(&pieces));
            pieces.push(piece(" ".repeat(rest), highlight));
        }
        painter.line(place, pieces);
        painter.zones.add(place, Target::Row(index));
        if let Some(target) = check {
            let box_area = Rect::new(place.x, place.y, CHECK_WIDTH, 1).intersection(place);
            painter.zones.add(box_area, target);
        }
    }
    if overflow {
        draw_scrollbar(painter, app, area);
    }
}

fn draw_empty_list(painter: &mut Painter, app: &App, area: Rect) {
    let t = t();
    let (message, advice) = if !app.query.text.is_empty() {
        (
            (t.no_match)(app.query.text.trim(), app.scope()),
            t.no_match_advice,
        )
    } else if app.hidden != Default::default() {
        (t.nothing_compatible.to_owned(), t.nothing_compatible_advice)
    } else {
        (t.empty_folder.to_owned(), "")
    };
    let theme = painter.theme;
    let start = area.y + app.rows.len() as u16 + 1;
    for (line, (text, style)) in [(message, Style::new()), (advice.to_owned(), theme.dim())]
        .into_iter()
        .enumerate()
    {
        let y = start + line as u16;
        if y < area.bottom() {
            let place = Rect::new(area.x + 1, y, area.width.saturating_sub(1), 1);
            painter.line(place, vec![piece(text, style)]);
        }
    }
}

/// Underline what matched the search, when letter case does not shift the positions.
fn matched_name(app: &App, name: &str, style: Style, theme: Theme) -> Vec<Piece> {
    let lower = name.to_lowercase();
    let mut marks = vec![false; name.len()];
    if lower.len() == name.len() {
        for term in app.query.text.to_lowercase().split_whitespace() {
            if let Some(start) = lower.rfind(term) {
                marks[start..start + term.len()].fill(true);
            }
        }
    }
    let folder = app.name_start(name);
    styled(name, |index| {
        if marks[index] {
            theme.matched()
        } else if index < folder {
            theme.dim()
        } else {
            style
        }
    })
}

fn draw_scrollbar(painter: &mut Painter, app: &App, area: Rect) {
    let theme = painter.theme;
    let column = Rect::new(area.right() - 1, area.y, 1, area.height);
    let height = usize::from(area.height);
    let thumb = (height * height / app.rows.len()).max(1);
    let last_offset = app.rows.len() - app.page;
    let start = app.offset * (height - thumb) / last_offset.max(1);
    for line in start..start + thumb {
        let place = Rect::new(column.x, column.y + line as u16, 1, 1);
        painter.line(place, vec![piece(theme.scroll_thumb(), theme.accent())]);
    }
    painter.zones.add(column, Target::Scrollbar);
}

pub fn loading_line(theme: Theme, app: &App) -> Vec<Piece> {
    let (Some(loading), Some(label)) = (&app.loading, app.loading_label()) else {
        return Vec::new();
    };
    let elapsed = loading.started.elapsed();
    let mut pieces = vec![
        piece(theme.spinner(elapsed), theme.accent()),
        piece(format!(" {label}"), Style::new()),
    ];
    if elapsed.as_secs() > 0 {
        pieces.push(piece(format!("  {}", (t().duration)(elapsed)), theme.dim()));
    }
    pieces
}

fn draw_preview(painter: &mut Painter, app: &mut App, area: Rect) {
    if area.is_empty() {
        return;
    }
    let t = t();
    let theme = painter.theme;
    let queue = app.selection.len().min(usize::from(area.height) / 3);
    let mut body = area;
    if queue > 0 {
        body.height -= queue as u16 + 2;
        draw_queue(painter, app, area, queue);
    }
    app.update_preview();
    let Some(entry) = app.highlighted() else {
        return;
    };
    let row = |line: u16| Rect::new(body.x, body.y + line, body.width, 1).intersection(body);
    let name = entry.name.trim_end_matches('/');
    let title = truncate(name, body.width.into());
    painter.line(row(0), vec![piece(title, theme.strong())]);
    let Some(preview) = &mut app.preview else {
        painter.line(row(1), vec![piece(t.folder, theme.dim())]);
        return;
    };
    let kind = shell(
        &app.entries[match app.rows[app.cursor] {
            Row::Entry(index) => index,
            Row::Parent | Row::SearchFurther => return,
        }],
    );
    let mut problem = None;
    let summary = match &preview.contents {
        Some(Ok(code)) => (t.code_summary)(kind, code.size, code.lines.len()),
        Some(Err(error)) => {
            problem = Some(error.clone());
            String::new()
        }
        None => (t.read_code)(&key_label(KeyCode::Enter)),
    };
    painter.line(row(1), vec![piece(summary, theme.dim())]);
    let text = Rect::new(
        body.x,
        body.y + 3,
        body.width,
        body.height.saturating_sub(3),
    )
    .intersection(body);
    if let Some(problem) = problem {
        dialogs::paragraph(
            painter,
            text,
            &[
                (problem.cause.as_str(), theme.error()),
                (problem.advice.as_str(), Style::new()),
            ],
        );
        return;
    }
    draw_reader(painter, &mut preview.reader, text, kind);
    painter.zones.add(body, Target::Preview);
}

fn draw_queue(painter: &mut Painter, app: &App, area: Rect, shown: usize) {
    let theme = painter.theme;
    let t = t();
    let top = area.bottom() - shown as u16 - 1;
    let title = format!(" {} ", (t.queue)(app.selection.len()));
    let heading = Rect::new(area.x, top, area.width, 1);
    painter.rule(heading);
    painter.line(
        Rect::new(area.x + 1, top, area.width - 1, 1),
        vec![piece(title, theme.checked())],
    );
    let hidden = app.selection.len() - shown;
    for (index, entry) in app.selection.iter().take(shown).enumerate() {
        let place = Rect::new(area.x, top + 1 + index as u16, area.width, 1);
        if hidden > 0 && index + 1 == shown {
            let more = (t.queue_more)(hidden + 1);
            painter.line(place, vec![piece(format!("    {more}"), theme.dim())]);
        } else {
            painter.line(
                place,
                vec![
                    piece(format!("{:>3} ", index + 1), theme.checked()),
                    piece(entry.name.clone(), Style::new()),
                ],
            );
        }
    }
}

pub fn draw_reader(painter: &mut Painter, reader: &mut Reader, area: Rect, shell: Option<Shell>) {
    if area.is_empty() {
        return;
    }
    reader.resize(area.width.into(), area.height.into());
    let theme = painter.theme;
    let gutter = reader.gutter();
    for (offset, (index, range)) in reader
        .rows
        .iter()
        .skip(reader.scroll)
        .take(area.height.into())
        .enumerate()
    {
        let place = Rect::new(area.x, area.y + offset as u16, area.width, 1);
        let mut pieces = Vec::new();
        match &reader.lines[*index] {
            Line::Code(number, text) => {
                let label = if range.start == 0 {
                    format!("{number:>cells$}  ", cells = gutter - 2)
                } else {
                    " ".repeat(gutter)
                };
                pieces.push(piece(label, theme.dim()));
                match shell {
                    Some(shell) => {
                        let tokens = tokens(text, shell);
                        pieces.extend(styled(&text[range.clone()], |index| {
                            let index = range.start + index;
                            let token = tokens.partition_point(|(token, _)| token.end <= index);
                            match tokens[token].1 {
                                Token::Plain => Style::new(),
                                Token::Comment => theme.comment(),
                                Token::Text => theme.string(),
                                Token::Keyword => theme.keyword(),
                                Token::Variable => theme.variable(),
                            }
                        }));
                    }
                    None => pieces.push(piece(&text[range.clone()], Style::new())),
                }
            }
            line => {
                if matches!(line, Line::Prose(_)) {
                    let bar = theme.border().vertical_left;
                    pieces.push(piece(format!("{bar} "), theme.dim()));
                }
                pieces.push(piece(&line.text()[range.clone()], Style::new()));
            }
        }
        painter.line(place, pieces);
    }
}

fn draw_status(painter: &mut Painter, app: &App, areas: &Areas) {
    let theme = painter.theme;
    let t = t();
    let mut left = vec![piece(" ", Style::new())];
    if let Some(notice) = &app.notice {
        let (glyph, style) = match notice.tone {
            Tone::Neutral => ("", Style::new()),
            Tone::Success => (theme.success_glyph(), theme.success()),
            Tone::Failure => (theme.failure_glyph(), theme.error()),
        };
        if !glyph.is_empty() {
            left.push(piece(format!("{glyph} "), style));
        }
        left.push(piece(notice.text.clone(), style));
    } else if areas.preview.is_empty() && !app.selection.is_empty() {
        left.push(piece((t.queue)(app.selection.len()), theme.checked()));
        let names: Vec<String> = app
            .selection
            .iter()
            .enumerate()
            .map(|(index, entry)| format!("{} {}", index + 1, entry.name))
            .collect();
        let used = pieces_width(&left) + 4;
        let room = usize::from(areas.status.width).saturating_sub(used);
        left.push(piece(
            format!("   {}", truncate(&names.join("  "), room)),
            Style::new(),
        ));
    }
    let hidden = app.hidden;
    let missing = match (hidden.bash > 0, hidden.powershell > 0) {
        (true, false) => Some(Shell::Bash),
        (false, true) => Some(Shell::PowerShell),
        _ => None,
    };
    let mut text = (t.hidden)(hidden.bash + hidden.powershell, missing, hidden.others);
    if app.wide.as_ref().is_some_and(|wide| !wide.complete) {
        if !text.is_empty() {
            text.push_str(" · ");
        }
        text.push_str(t.search_incomplete);
    }
    let right = if text.is_empty() || app.loading.is_some() {
        Vec::new()
    } else {
        vec![piece(format!("{text} "), theme.dim())]
    };
    // The least urgent thing on this line: it never takes the place of another.
    if let Some(version) = app.newer.as_ref().filter(|_| left.len() == 1) {
        let announcement = piece((t.new_version)(version), theme.dim());
        let used = pieces_width(&left) + width(&announcement.text) + pieces_width(&right);
        if used < usize::from(areas.status.width) {
            left.push(announcement);
        }
    }
    painter.split_line(areas.status, left, right);
}

/// Order on screen, whatever the order in which actions give up their place.
const ACTION_ORDER: [Command; 14] = [
    Command::Back,
    Command::Open,
    Command::Toggle,
    Command::Search,
    Command::Run,
    Command::Clear,
    Command::Filter,
    Command::Parent,
    Command::Refresh,
    Command::Address,
    Command::Journal,
    Command::Compact,
    Command::Help,
    Command::Quit,
];

fn draw_actions(painter: &mut Painter, app: &App, area: Rect) {
    let t = t();
    if app.focus == Focus::Search && app.loading.is_none() {
        let mut rest = shift(area, 1);
        for (code, label) in [
            (KeyCode::Enter, t.open),
            (KeyCode::Tab, t.list),
            (KeyCode::Esc, t.clear_search),
        ] {
            let parts = painter.shortcut(&key_label(code), label, false);
            rest = shift(painter.group(rest, parts, Target::Key(code)), 3);
        }
        let arrows = format!("{} {}", key_label(KeyCode::Up), key_label(KeyCode::Down));
        let parts = painter.shortcut(&arrows, t.choose, false);
        painter.line(rest, parts.into());
        return;
    }
    let label = |command: Command| match command {
        Command::Run if app.selection.len() > 1 => {
            format!("{} ({})", (t.command)(command), app.selection.len())
        }
        Command::Filter if app.show_all => t.show_compatible.to_owned(),
        Command::Filter => t.show_all.to_owned(),
        _ => (t.command)(command).to_owned(),
    };
    let text = |command: Command| (key_label(keys(command)[0]), label(command));
    let mut shown = actions(app);
    let cells = |commands: &[Command], gap: usize| -> usize {
        commands
            .iter()
            .map(|command| {
                let (key, label) = text(*command);
                width(&key) + 1 + width(&label) + gap
            })
            .sum::<usize>()
            + 1
            - gap
    };
    let available = usize::from(area.width);
    let smallest_gap = if available < 32 { 1 } else { 2 };
    while shown.len() > 1 && cells(&shown, smallest_gap) > available {
        shown.pop();
    }
    shown.sort_by_key(|command| ACTION_ORDER.iter().position(|known| known == command));
    let gap = if cells(&shown, 3) <= available {
        3
    } else {
        smallest_gap
    };
    let mut rest = shift(area, 1);
    for (index, command) in shown.iter().enumerate() {
        let focused = app.focus == Focus::Actions && app.focus_index == index;
        let (key, label) = text(*command);
        let mut parts = painter.shortcut(&key, &label, focused);
        if *command == Command::Compact && app.theme.compact && !focused {
            parts[2].style = painter.theme.strong().add_modifier(Modifier::UNDERLINED);
        }
        rest = shift(
            painter.group(rest, parts, Target::Command(*command)),
            gap as u16,
        );
    }
}
