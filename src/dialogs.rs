//! Pages and boxes shown above the list.
use crate::{
    app::{App, Contents, Dialog, Form, Overlay, Report, Sheet, StepResult, Tone},
    cells::{compact_location, truncate, width, wrap},
    code::{Line, Reader},
    keys::{buttons, Button, EXECUTE, HELP, SERIES_DOWN, SERIES_REMOVE, SERIES_UP},
    location::location_label,
    mouse::Target,
    paint::{button_rows, key_label, piece, pieces_width, Painter, Piece},
    run_options::{FieldKind, OptionsEditor, RunOptions},
    script::shell,
    texts::{t, Problem},
    view::{draw_reader, loading_line},
};
use crossterm::event::KeyCode;
use ratatui::{
    layout::Rect,
    style::{Modifier, Style},
    widgets::{Block, Borders},
};

use std::time::Instant;

const BOX_WIDTH: u16 = 68;
const RULED_PAGE_HEIGHT: u16 = 10;

pub fn draw(painter: &mut Painter, app: &mut App) {
    app.update_sheet();
    // Only the last one is usable: it hides the others, or leaves the list around it.
    let Some(mut overlay) = app.overlays.pop() else {
        return;
    };
    let mut buttons = buttons(app, &overlay.dialog);
    if matches!(overlay.dialog, Dialog::Series { .. }) {
        fit_series_buttons(painter.frame.area(), &mut buttons);
    }
    if let Some(button) = buttons.iter_mut().find(|button| button.key == EXECUTE) {
        overlay.asked.get_or_insert_with(Instant::now);
        button.ready = overlay.answerable();
    }
    let footer = Footer {
        question: None,
        buttons: &buttons,
        focused: overlay.button,
    };
    match &mut overlay.dialog {
        Dialog::SavedSources { cursor } => draw_saved_sources(painter, app, *cursor, footer),
        Dialog::Script(sheet) => draw_sheet(painter, app, sheet, footer),
        Dialog::Options(editor) => draw_options(painter, app, editor, footer),
        Dialog::Series { cursor, options } => {
            let details = app
                .selection
                .get(*cursor)
                .and_then(|entry| options.get(&entry.url))
                .map_or_else(String::new, RunOptions::summary);
            draw_series(painter, app, *cursor, details, footer);
        }
        Dialog::Report(report) => draw_report(painter, app, report, footer),
        Dialog::Journal(reader) => {
            let page = Page {
                title: t().journal_title.to_owned(),
                ..Page::default()
            };
            let body = draw_page(painter, app, page, footer, Some(reader));
            draw_reader(painter, reader, body, None);
        }
        Dialog::Output { name, reader, .. } => {
            let page = Page {
                title: (t().output_title)(name),
                ..Page::default()
            };
            let body = draw_page(painter, app, page, footer, Some(reader));
            draw_reader(painter, reader, body, None);
        }
        Dialog::Help(reader) => draw_help(painter, app, reader, footer),
        Dialog::Address { .. }
        | Dialog::Username { .. }
        | Dialog::Password { .. }
        | Dialog::Problem { .. }
        | Dialog::Quit => draw_box(painter, app, &overlay, footer),
    }
    app.overlays.push(overlay);
}

/// Keep space for a script row when full edit labels would fill the page.
fn fit_series_buttons(screen: Rect, buttons: &mut [Button]) {
    let reserved = if screen.height >= RULED_PAGE_HEIGHT {
        4 // Title, two rules and a script row.
    } else {
        2 // Title and a script row.
    };
    if button_rows(screen.width, buttons) > screen.height.saturating_sub(reserved) {
        for button in buttons {
            button.label = match button.key {
                SERIES_UP => "^",
                SERIES_DOWN => "v",
                SERIES_REMOVE => "-",
                _ => button.label,
            };
        }
    }
}

/// Wrapped lines of text; returns the number of rows used.
pub fn paragraph(painter: &mut Painter, area: Rect, lines: &[(&str, Style)]) -> u16 {
    let mut used = 0;
    for (text, style) in lines {
        for range in wrap(text, area.width.into(), true) {
            if used >= area.height {
                return used;
            }
            let place = Rect::new(area.x, area.y + used, area.width, 1);
            painter.line(place, vec![piece(&text[range], *style)]);
            used += 1;
        }
    }
    used
}

/// Last row of a dialog: what is asked, then the possible answers.
struct Footer<'a> {
    question: Option<&'static str>,
    buttons: &'a [Button],
    focused: Option<usize>,
}

#[derive(Default)]
struct Page {
    title: String,
    details: String,
    subtitle: String,
    warnings: Vec<String>,
    counter: String,
}

/// A dialog that takes the whole screen, because reading needs it. Returns its body.
fn draw_page(
    painter: &mut Painter,
    app: &App,
    page: Page,
    footer: Footer,
    reader: Option<&mut Reader>,
) -> Rect {
    let screen = painter.frame.area();
    painter.cover(screen);
    let theme = painter.theme;
    let margin = |area: Rect| Rect {
        x: area.x + 1,
        width: area.width.saturating_sub(2),
        ..area
    };
    let row = |y: u16| Rect::new(screen.x, y, screen.width, 1);
    let ruled = screen.height >= RULED_PAGE_HEIGHT;
    let question_fits = footer.question.is_some_and(|question| {
        width(question) + 1 + buttons_width(footer.buttons) < screen.width.into()
    });
    let question_row = u16::from(footer.question.is_some() && !question_fits && ruled);
    let button_height = button_rows(screen.width, footer.buttons)
        .clamp(1, screen.height.saturating_sub(question_row).max(1));
    let footer_height = button_height + question_row;
    let last = screen.bottom().saturating_sub(footer_height);

    let title = truncate(&page.title, margin(screen).width.into());
    painter.split_line(
        margin(row(screen.y)),
        vec![piece(title, theme.strong())],
        vec![piece(page.details, theme.dim())],
    );
    let mut top = screen.y + 1;
    if ruled && !page.subtitle.is_empty() {
        let subtitle = compact_location(&page.subtitle, margin(screen).width.into());
        painter.line(margin(row(top)), vec![piece(subtitle, theme.dim())]);
        top += 1;
    }
    for warning in &page.warnings {
        let room = Rect {
            height: 2,
            ..margin(row(top))
        };
        top += paragraph(painter, room, &[(warning, theme.warning())]);
    }
    let mut body = margin(Rect::new(
        screen.x,
        top,
        screen.width,
        last.saturating_sub(top),
    ));
    if ruled {
        painter.rule(row(top));
        painter.rule(row(last - 1));
        body.y += 1;
        body.height = body.height.saturating_sub(2);
        let counter = match reader {
            Some(reader) => {
                reader.resize(body.width.into(), body.height.into());
                reading_position(reader, body.height.into())
            }
            None => page.counter,
        };
        if !counter.is_empty() {
            let end = margin(row(last - 1));
            painter.split_line(
                end,
                Vec::new(),
                vec![piece(format!(" {counter} "), theme.dim())],
            );
        }
    }

    let footer_row = Rect {
        height: footer_height,
        ..row(last)
    };
    if let Some(notice) = &app.notice {
        // A message about this page replaces its buttons until the next key.
        let style = match notice.tone {
            Tone::Neutral => Style::new(),
            Tone::Success => theme.success(),
            Tone::Failure => theme.error(),
        };
        painter.line(margin(footer_row), vec![piece(notice.text.clone(), style)]);
        return body;
    }
    let mut room = Rect {
        height: button_height,
        ..row(last + question_row)
    };
    if let Some(question) = footer.question {
        let asked = vec![piece(format!(" {question} "), theme.strong())];
        if question_fits {
            room = painter.line(room, asked);
        } else if question_row > 0 {
            painter.line(row(last), asked);
        }
    }
    painter.buttons(room, footer.buttons, footer.focused);
    body
}

fn buttons_width(buttons: &[Button]) -> usize {
    buttons
        .iter()
        .map(|button| width(&key_label(button.key)) + width(button.label) + 4)
        .sum()
}

fn reading_position(reader: &Reader, height: usize) -> String {
    if !reader.overflows() {
        return String::new();
    }
    let last = (reader.scroll + height).min(reader.rows.len());
    format!(
        "{} {} {}   {}–{last}/{}",
        key_label(KeyCode::Up),
        key_label(KeyCode::Down),
        t().scroll,
        reader.scroll + 1,
        reader.rows.len()
    )
}

fn draw_sheet(painter: &mut Painter, app: &App, sheet: &mut Sheet, mut footer: Footer) {
    let t = t();
    let theme = painter.theme;
    let kind = shell(&sheet.entry);
    let mut page = Page {
        title: sheet.entry.name.clone(),
        subtitle: location_label(&sheet.entry.url),
        ..Page::default()
    };
    if let Contents::Ready(code) = &sheet.contents {
        page.details = (t.code_summary)(kind, code.size, code.lines.len());
        if sheet.options.len() > 0 {
            page.warnings.push(sheet.options.summary());
        }
        if code.hidden_characters {
            page.warnings.push(t.hidden_characters.to_owned());
        }
        if code.truncated() {
            let Problem { cause, advice } = (t.code_truncated)(code.bytes.len() as u64);
            page.warnings.push(format!("{cause} {advice}"));
        }
        if let Some(missing) = app.missing_shell(sheet) {
            let Problem { cause, advice } = (t.shell_missing)(missing);
            page.warnings.push(format!("{cause} {advice}"));
        }
        if sheet.elevate {
            page.warnings.insert(0, t.sudo_warning.to_owned());
            if !sheet.options.environment.is_empty() {
                page.warnings.push(t.sudo_environment.problem().cause);
            }
        }
        if app.runnable(sheet).is_some() {
            let wide = painter.frame.area().width >= 72;
            footer.question = Some(if sheet.elevate {
                t.sudo_question
            } else if wide {
                t.run_question
            } else {
                t.run_question_short
            });
        }
    }
    let body = draw_page(painter, app, page, footer, Some(&mut sheet.reader));
    match &sheet.contents {
        Contents::Loading => {
            let line = match &app.loading {
                Some(_) => loading_line(theme, app),
                None => vec![piece(t.loading_code, Style::new())],
            };
            painter.line(body, line);
        }
        Contents::Failed(problem) => {
            draw_problem(painter, body, problem);
        }
        Contents::Ready(code) if code.lines.is_empty() && sheet.reader.lines.is_empty() => {
            painter.line(body, vec![piece(t.empty_file, theme.dim())]);
        }
        Contents::Ready(_) => draw_reader(painter, &mut sheet.reader, body, kind),
    }
}

fn draw_problem(painter: &mut Painter, area: Rect, problem: &Problem) {
    let theme = painter.theme;
    paragraph(
        painter,
        area,
        &[
            (&problem.cause, theme.error()),
            (&problem.advice, Style::new()),
        ],
    );
}

/// Rows of a page with one highlighted, scrolled so that it stays visible.
fn draw_rows(
    painter: &mut Painter,
    area: Rect,
    cursor: usize,
    count: usize,
    active: bool,
    mut row: impl FnMut(usize) -> Vec<Piece>,
) {
    if area.is_empty() {
        return;
    }
    let first = (cursor + 1).saturating_sub(area.height.into());
    for (line, index) in (first..count).take(area.height.into()).enumerate() {
        let place = Rect::new(area.x, area.y + line as u16, area.width, 1);
        let mut pieces = row(index);
        if index == cursor && active {
            let style = painter.theme.focused();
            for part in &mut pieces {
                part.style = style;
            }
            let rest = usize::from(area.width).saturating_sub(pieces_width(&pieces));
            pieces.push(piece(" ".repeat(rest), style));
        }
        painter.line(place, pieces);
        painter.zones.add(place, Target::DialogRow(index));
    }
}

fn draw_options(painter: &mut Painter, app: &App, editor: &OptionsEditor, footer: Footer) {
    let t = t();
    let theme = painter.theme;
    let mut page = Page {
        title: t.run_options.to_owned(),
        ..Page::default()
    };
    let active = footer.focused.is_none();
    if let Some(field) = &editor.field {
        let texts = match &field.kind {
            FieldKind::Argument => FieldTexts {
                label: t.argument_value,
                hint: t.argument_hint,
                secret: false,
            },
            FieldKind::Name => FieldTexts {
                label: t.variable_name,
                hint: "",
                secret: false,
            },
            FieldKind::Value(name) => {
                page.subtitle.clone_from(name);
                FieldTexts {
                    label: t.variable_value,
                    hint: t.variable_hint,
                    secret: true,
                }
            }
        };
        let body = draw_page(painter, app, page, footer, None);
        draw_form(painter, app, body, &field.form, texts, active);
        return;
    }
    let body = draw_page(painter, app, page, footer, None);
    if editor.options.len() == 0 {
        paragraph(painter, body, &[(t.no_options, theme.dim())]);
    }
    draw_rows(
        painter,
        body,
        editor.cursor,
        editor.options.len(),
        active,
        |index| {
            let label = if let Some(argument) = editor.options.arguments.get(index) {
                format!("{} {}  {argument:?}", t.add_argument, index + 1)
            } else {
                let (name, _) = &editor.options.environment[index - editor.options.arguments.len()];
                format!("{name} = ••••")
            };
            vec![piece(truncate(&label, body.width.into()), Style::new())]
        },
    );
}

fn draw_series(painter: &mut Painter, app: &App, cursor: usize, details: String, footer: Footer) {
    let t = t();
    let theme = painter.theme;
    let count = app.selection.len();
    let page = Page {
        title: (t.series_question)(count),
        details,
        counter: format!(
            "{} {}   {}/{count}",
            key_label(KeyCode::Enter),
            t.read,
            cursor + 1
        ),
        ..Page::default()
    };
    let active = footer.focused.is_none();
    let body = draw_page(painter, app, page, footer, None);
    let name_width = app
        .selection
        .iter()
        .map(|entry| width(&entry.name))
        .max()
        .unwrap_or(0)
        .min(usize::from(body.width) * 2 / 5);
    draw_rows(painter, body, cursor, count, active, |index| {
        let entry = &app.selection[index];
        let name = truncate(&entry.name, name_width);
        let padding = " ".repeat(name_width.saturating_sub(width(&name)) + 2);
        let kind = shell(entry).map_or("", t.shell);
        let used = 5 + name_width + 2 + 12;
        let room = usize::from(body.width).saturating_sub(used);
        let location = location_label(&entry.url);
        let folder = location
            .rsplit_once(['/', '\\'])
            .map_or(location.clone(), |(folder, _)| folder.to_owned());
        vec![
            piece(format!("{:>3}  ", index + 1), theme.checked()),
            piece(name, Style::new()),
            piece(format!("{padding}{kind:<12}"), theme.dim()),
            piece(compact_location(&folder, room), theme.dim()),
        ]
    });
}

fn draw_saved_sources(painter: &mut Painter, app: &App, cursor: usize, footer: Footer) {
    let t = t();
    let theme = painter.theme;
    let rows: Vec<_> = app.saved_sources.rows().collect();
    let page = Page {
        title: t.saved_sources_title.to_owned(),
        warnings: (!app.saved_sources.is_persistent())
            .then(|| t.saved_sources_in_memory.to_owned())
            .into_iter()
            .collect(),
        ..Page::default()
    };
    let active = footer.focused.is_none();
    let body = draw_page(painter, app, page, footer, None);
    if rows.is_empty() {
        painter.line(body, vec![piece(t.saved_sources_empty, theme.dim())]);
        return;
    }
    draw_rows(painter, body, cursor, rows.len(), active, |index| {
        let (favorite, url) = rows[index];
        let label = location_label(url);
        let available = usize::from(body.width.saturating_sub(2));
        vec![
            piece(if favorite { "* " } else { "  " }, theme.accent()),
            piece(compact_location(&label, available), Style::new()),
        ]
    });
}

fn draw_report(painter: &mut Painter, app: &App, report: &Report, footer: Footer) {
    let t = t();
    let theme = painter.theme;
    let total = report.steps.len();
    let succeeded = count(report, |result| matches!(result, StepResult::Finished));
    let skipped = count(report, |result| matches!(result, StepResult::NotRun));
    let page = Page {
        title: (t.series_summary)(succeeded, total - succeeded - skipped, skipped),
        counter: format!("{}/{total}", report.cursor + 1),
        ..Page::default()
    };
    let active = footer.focused.is_none();
    let body = draw_page(painter, app, page, footer, None);
    let name_width = report
        .steps
        .iter()
        .map(|step| width(&step.entry.name))
        .max()
        .unwrap_or(0)
        .min(usize::from(body.width) / 2);
    draw_rows(painter, body, report.cursor, total, active, |index| {
        let step = &report.steps[index];
        let elapsed = (t.duration)(step.duration);
        let (glyph, style, text) = match &step.result {
            StepResult::Finished => (theme.success_glyph(), theme.success(), elapsed),
            StepResult::Failed(code) => (
                theme.failure_glyph(),
                theme.error(),
                format!("{} · {elapsed}", (t.exit_code)(*code)),
            ),
            StepResult::NotStarted(problem) => (
                theme.failure_glyph(),
                theme.error(),
                (t.could_not_start)(&problem.cause),
            ),
            StepResult::NotRun => ("-", theme.dim(), t.not_run.to_owned()),
        };
        let name = truncate(&step.entry.name, name_width);
        let padding = " ".repeat(name_width.saturating_sub(width(&name)) + 2);
        vec![
            piece(format!("{glyph} "), style),
            piece(format!("{:>2}  ", index + 1), theme.dim()),
            piece(name, Style::new()),
            piece(padding, Style::new()),
            piece(text, style),
        ]
    });
}

fn count(report: &Report, matches: impl Fn(&StepResult) -> bool) -> usize {
    report
        .steps
        .iter()
        .filter(|step| matches(&step.result))
        .count()
}

fn draw_help(painter: &mut Painter, app: &App, reader: &mut Reader, footer: Footer) {
    let t = t();
    let theme = painter.theme;
    if reader.lines.is_empty() {
        // Laid out as plain lines, so the page scrolls like any other.
        let mut lines = Vec::new();
        for (section, topics) in HELP {
            if !lines.is_empty() {
                lines.push(String::new());
            }
            lines.push((t.section)(*section).to_owned());
            for (topic, keys) in *topics {
                let keys = keys.label();
                let padding = " ".repeat(20usize.saturating_sub(width(&keys)));
                lines.push(format!("  {keys}{padding}{}", (t.topic)(*topic)));
            }
        }
        reader.set_lines(lines.into_iter().map(Line::Output).collect());
    }
    let page = Page {
        title: t.help_title.to_owned(),
        details: concat!("MyEasyToolkit ", env!("CARGO_PKG_VERSION")).to_owned(),
        ..Page::default()
    };
    let body = draw_page(painter, app, page, footer, Some(reader));
    draw_reader(painter, reader, body, None);
    // Section titles and keys stand out without a second layout.
    for (line, (index, range)) in reader
        .rows
        .iter()
        .skip(reader.scroll)
        .take(body.height.into())
        .enumerate()
    {
        let text = reader.lines[*index].text();
        let cells = if !text.starts_with(' ') {
            body.width
        } else if range.start == 0 {
            22
        } else {
            0
        };
        let place = Rect::new(body.x, body.y + line as u16, cells.min(body.width), 1);
        let style = if text.starts_with(' ') {
            theme.accent()
        } else {
            theme.strong().add_modifier(Modifier::UNDERLINED)
        };
        let drawn = Rect {
            width: place.width.min(width(text) as u16),
            ..place
        };
        painter.fill(drawn, style);
    }
}

/// A question or a field, centered above the list.
fn draw_box(painter: &mut Painter, app: &App, overlay: &Overlay, footer: Footer) {
    let t = t();
    let theme = painter.theme;
    let screen = painter.frame.area();
    let (title, height) = match &overlay.dialog {
        Dialog::Address { source, .. } => ((t.address_title)(*source).to_owned(), 10),
        Dialog::Username { action, .. } | Dialog::Password { action, .. } => {
            let host = action.url().host_str().unwrap_or_default();
            ((t.login_title)(host), 10)
        }
        Dialog::Quit => (t.quit_title.to_owned(), 5),
        _ => (t.problem_title.to_owned(), 8),
    };
    let box_width = screen.width.saturating_sub(2).min(BOX_WIDTH);
    let box_height = screen.height.saturating_sub(1).min(height);
    let place = Rect::new(
        screen.x + (screen.width - box_width) / 2,
        screen.y + (screen.height - box_height) / 2,
        box_width,
        box_height,
    );
    painter.cover(place);
    painter.frame.render_widget(
        Block::new()
            .title(format!(" {title} "))
            .title_style(theme.strong())
            .borders(Borders::ALL)
            .border_set(theme.border())
            .border_style(theme.accent()),
        place,
    );
    let inner = Rect::new(
        place.x + 2,
        place.y + 1,
        place.width.saturating_sub(4),
        place.height.saturating_sub(2),
    )
    .intersection(place);
    let button_rows = button_rows(inner.width + 1, footer.buttons).min(inner.height);
    let buttons_area = Rect::new(
        inner.x.saturating_sub(1),
        inner.bottom() - button_rows,
        inner.width + 1,
        button_rows,
    )
    .intersection(place);
    let body = Rect {
        height: inner.height - button_rows,
        ..inner
    };
    let active = footer.focused.is_none();
    match &overlay.dialog {
        Dialog::Address { source, form } => {
            let texts = FieldTexts {
                label: (t.address_label)(*source),
                hint: (t.address_example)(*source),
                secret: false,
            };
            draw_form(painter, app, body, form, texts, active);
        }
        Dialog::Username { form, .. } => {
            let texts = FieldTexts {
                label: t.username,
                hint: t.credentials_note,
                secret: false,
            };
            draw_form(painter, app, body, form, texts, active);
        }
        Dialog::Password { form, .. } => {
            let texts = FieldTexts {
                label: t.password,
                hint: t.credentials_note,
                secret: true,
            };
            draw_form(painter, app, body, form, texts, active);
        }
        Dialog::Problem { problem, .. } => draw_problem(painter, body, problem),
        Dialog::Quit => {
            let question = (t.quit_question)(app.selection.len());
            paragraph(painter, body, &[(&question, Style::new())]);
        }
        _ => {}
    }
    painter.buttons(buttons_area, footer.buttons, footer.focused);
}

struct FieldTexts {
    label: &'static str,
    hint: &'static str,
    secret: bool,
}

fn draw_form(
    painter: &mut Painter,
    app: &App,
    area: Rect,
    form: &Form,
    texts: FieldTexts,
    active: bool,
) {
    let theme = painter.theme;
    let row = |line: u16| Rect::new(area.x, area.y + line, area.width, 1).intersection(area);
    painter.line(row(0), vec![piece(texts.label, theme.strong())]);
    let field = row(1);
    if !field.is_empty() {
        let (text, caret) = form.input.visible(field.width.into(), texts.secret);
        painter.line(field, vec![piece(text, Style::new())]);
        painter.fill(field, Style::new().add_modifier(Modifier::UNDERLINED));
        painter.zones.add(field, Target::Field);
        if app.loading.is_none() && active {
            painter
                .frame
                .set_cursor_position((field.x + caret as u16, field.y));
        }
    }
    let message = Rect::new(
        area.x,
        area.y + 3,
        area.width,
        area.height.saturating_sub(3),
    )
    .intersection(area);
    if app.loading.is_some() {
        painter.line(message, loading_line(theme, app));
    } else if let Some(problem) = &form.problem {
        draw_problem(painter, message, problem);
    } else {
        paragraph(painter, message, &[(texts.hint, theme.dim())]);
    }
}
