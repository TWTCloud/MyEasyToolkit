use crate::{
    app::{App, Focus, Mode},
    console,
    location::{location_label, source_for, Source},
    script::is_script,
};
use ratatui::{
    backend::Backend,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Clear, List, ListItem, Paragraph, Wrap},
    Frame, Terminal,
};
use std::io;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

pub struct UiAreas {
    pub header: Rect,
    pub sources: Rect,
    pub location: Rect,
    pub filter: Rect,
    pub list: Rect,
    pub description: Rect,
    pub selection: Option<Rect>,
    pub batch_bar: Rect,
    pub footer: Rect,
}
impl UiAreas {
    pub fn new(area: Rect) -> Self {
        let parts = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(if area.height < 28 { 1 } else { 2 }),
                Constraint::Length(if area.height < 28 { 1 } else { 2 }),
                Constraint::Length(3),
                Constraint::Length(1),
                Constraint::Min(3),
                Constraint::Length(if area.height >= 28 {
                    7
                } else if area.height >= 20 {
                    5
                } else if area.height >= 16 {
                    4
                } else if area.height >= 11 {
                    3
                } else {
                    0
                }),
                Constraint::Length(2),
                Constraint::Length(2),
            ])
            .split(area);
        let (list, selection) = if parts[4].width >= 92 && parts[4].height >= 8 {
            let columns = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([
                    Constraint::Min(45),
                    Constraint::Length(1),
                    Constraint::Length(30),
                ])
                .split(parts[4]);
            (columns[0], Some(columns[2]))
        } else {
            (parts[4], None)
        };
        Self {
            header: parts[0],
            sources: parts[1],
            location: parts[2],
            filter: parts[3],
            list,
            description: parts[5],
            selection,
            batch_bar: parts[6],
            footer: parts[7],
        }
    }
}

// Keep the end of long locations visible without splitting UTF-8 characters.
pub fn compact_location(text: &str, width: usize) -> String {
    if UnicodeWidthStr::width(text) <= width {
        return text.to_string();
    }
    if width == 0 {
        return String::new();
    }
    let available = width - 1;
    let prefix_width = available / 3;
    let suffix_width = available - prefix_width;
    let mut prefix = String::new();
    let mut used = 0;
    for c in text.chars() {
        let w = UnicodeWidthChar::width(c).unwrap_or(0);
        if used + w > prefix_width {
            break;
        }
        prefix.push(c);
        used += w;
    }
    let mut suffix = Vec::new();
    used = 0;
    for c in text.chars().rev() {
        let w = UnicodeWidthChar::width(c).unwrap_or(0);
        if used + w > suffix_width {
            break;
        }
        suffix.push(c);
        used += w;
    }
    format!(
        "{}…{}",
        prefix,
        suffix.into_iter().rev().collect::<String>()
    )
}
pub fn wrap_description(text: &str, width: usize) -> Vec<String> {
    if width == 0 {
        return vec![];
    }
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let mut line = String::new();
        let mut used = 0;
        for c in paragraph.chars() {
            let w = UnicodeWidthChar::width(c).unwrap_or(0);
            if used + w > width && !line.is_empty() {
                lines.push(std::mem::take(&mut line));
                used = 0;
            }
            if w <= width {
                line.push(c);
                used += w;
            }
        }
        lines.push(line);
    }
    lines
}
pub fn popup_area(area: Rect) -> Rect {
    let width = area.width.saturating_sub(2).min(76);
    let height = area.height.saturating_sub(2).min(8);
    Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    )
}
pub fn batch_popup_area(area: Rect) -> Rect {
    let width = area.width.saturating_sub(2).min(90);
    let height = area.height.saturating_sub(2).min(18);
    Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    )
}
pub fn dialog_buttons(
    width: u16,
    authentication: bool,
) -> (&'static str, &'static str, &'static str) {
    if width < 30 {
        if authentication {
            ("[OK]", "[Annul.]", " ")
        } else {
            ("[Oui]", "[Non]", " ")
        }
    } else if authentication {
        ("[Continuer]", "[Annuler]", "   ")
    } else {
        ("[Exécuter]", "[Annuler]", "   ")
    }
}

pub fn source_layout(area: Rect) -> (&'static str, [&'static str; 3], &'static str, [Rect; 3]) {
    let prefix = if area.width >= 54 {
        " Choisir une source : "
    } else {
        " "
    };
    let labels = if area.width < 28 {
        ["[1 L]", "[2 H]", "[3 G]"]
    } else if area.width < 32 {
        ["[1 Local]", "[2 HTTP]", "[3 Git]"]
    } else {
        ["[1 Local]", "[2 HTTP]", "[3 GitHub]"]
    };
    let gap = if area.width < 32 { " " } else { "  " };
    let mut x = area.x.saturating_add(UnicodeWidthStr::width(prefix) as u16);
    let mut bounds = [Rect::default(); 3];
    for (index, label) in labels.iter().enumerate() {
        let width = (UnicodeWidthStr::width(*label) as u16).min(area.right().saturating_sub(x));
        bounds[index] = Rect::new(x.min(area.right()), area.y, width, area.height.min(1));
        x = x.saturating_add(
            UnicodeWidthStr::width(*label) as u16 + UnicodeWidthStr::width(gap) as u16,
        );
    }
    (prefix, labels, gap, bounds)
}

pub fn draw(frame: &mut Frame, app: &mut App) {
    let areas = UiAreas::new(frame.area());
    let accent = Style::default().add_modifier(Modifier::BOLD);
    let focused = |selected: bool| {
        if selected {
            accent.add_modifier(Modifier::REVERSED)
        } else {
            accent
        }
    };
    let heading = " MyEasyToolkit  /  vos scripts en un seul endroit";
    let mut header = vec![Span::styled(" MyEasyToolkit", accent)];
    if areas.header.width >= 50 {
        header.push(Span::raw("  /  vos scripts en un seul endroit"));
    }
    if areas.header.width >= 72 {
        let version = format!("v{}  ", env!("CARGO_PKG_VERSION"));
        let gap = usize::from(areas.header.width).saturating_sub(
            UnicodeWidthStr::width(heading) + UnicodeWidthStr::width(version.as_str()),
        );
        header.push(Span::raw(" ".repeat(gap)));
        header.push(Span::styled(version, Style::default()));
    }
    frame.render_widget(Paragraph::new(Line::from(header)), areas.header);
    let active = if matches!(app.mode, Mode::Url) {
        app.input_source
    } else {
        app.current.as_ref().map_or(Source::Local, source_for)
    };
    let source_style = |source| {
        if matches!(app.mode, Mode::Browsing)
            && app.focus == Focus::Sources
            && app.source_cursor == source
        {
            // Reverse video remains visible in terminals that disable color.
            Style::default().add_modifier(Modifier::BOLD | Modifier::REVERSED)
        } else if active == source {
            Style::default().add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
        } else {
            Style::default()
        }
    };
    let (prefix, labels, gap, _) = source_layout(areas.sources);
    let sources = Line::from(vec![
        Span::raw(prefix),
        Span::styled(labels[0], source_style(Source::Local)),
        Span::raw(gap),
        Span::styled(labels[1], source_style(Source::Http)),
        Span::raw(gap),
        Span::styled(labels[2], source_style(Source::Github)),
    ]);
    frame.render_widget(Paragraph::new(sources), areas.sources);
    let editing = matches!(app.mode, Mode::Url);
    let title = if editing {
        if app.input_source == Source::Github {
            " Dépôt GitHub public · Entrée pour ouvrir "
        } else {
            " Adresse HTTP · Entrée pour ouvrir "
        }
    } else if app
        .current
        .as_ref()
        .is_some_and(|url| source_for(url) != Source::Local)
    {
        " Emplacement · Entrée ou clic pour modifier "
    } else {
        " Emplacement actuel "
    };
    frame.render_widget(
        Block::default()
            .title(title)
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(if editing {
                accent
            } else if matches!(app.mode, Mode::Browsing) && app.focus == Focus::Location {
                focused(true)
            } else {
                Style::default()
            }),
        areas.location,
    );
    if areas.location.width > 2 && areas.location.height > 2 {
        let field = Rect::new(
            areas.location.x + 1,
            areas.location.y + 1,
            areas.location.width - 2,
            1,
        );
        if editing {
            let (text, caret) = app.input.visible(field.width as usize, false);
            let padding =
                usize::from(field.width).saturating_sub(UnicodeWidthStr::width(text.as_str()));
            frame.render_widget(
                Paragraph::new(format!("{text}{}", " ".repeat(padding)))
                    .style(Style::default().add_modifier(Modifier::UNDERLINED)),
                field,
            );
            if app.auth_focus == 0 {
                frame.set_cursor_position((field.x + caret as u16, field.y));
            }
        } else {
            let text = app
                .current
                .as_ref()
                .map_or_else(|| "Choisissez une source".to_string(), location_label);
            frame.render_widget(
                Paragraph::new(compact_location(&text, field.width as usize)),
                field,
            );
        }
    }
    let filter = if app.show_all {
        " [t Filtre]  Tous les fichiers"
    } else {
        " [t Filtre]  Compatibles"
    };
    frame.render_widget(
        Paragraph::new(filter).style(focused(
            matches!(app.mode, Mode::Browsing) && app.focus == Focus::Filter,
        )),
        areas.filter,
    );
    let items: Vec<ListItem> = app
        .entries
        .iter()
        .map(|entry| {
            let kind = match (app.icons, entry.directory, is_script(entry)) {
                (true, true, _) => "📁  ",
                (true, false, true) => "📜  ",
                (true, false, false) => "📄  ",
                (false, true, _) => "[D] ",
                (false, false, true) => "[S] ",
                _ => "[F] ",
            };
            let selection = if is_script(entry) {
                app.selected_scripts
                    .iter()
                    .position(|item| item.url == entry.url)
                    .map_or_else(|| " [  ] ".to_string(), |i| format!(" [{:>2}] ", i + 1))
            } else {
                "      ".to_string()
            };
            let mut spans = vec![
                Span::styled(selection, Style::default().add_modifier(Modifier::BOLD)),
                Span::styled(
                    kind,
                    if entry.directory {
                        Style::default().add_modifier(Modifier::BOLD)
                    } else {
                        Style::default()
                    },
                ),
                Span::raw(&entry.name),
            ];
            if areas.list.width >= 55 {
                if let Some(Ok(text)) = app.description(entry) {
                    if let Some(summary) = text.lines().find(|line| !line.trim().is_empty()) {
                        let used = UnicodeWidthStr::width(entry.name.as_str()) + 12;
                        let column = (usize::from(areas.list.width) * 2 / 5).max(28);
                        if used < column {
                            spans.push(Span::raw(" ".repeat(column - used)));
                            spans.push(Span::styled(
                                compact_location(
                                    summary,
                                    usize::from(areas.list.width).saturating_sub(column + 3),
                                ),
                                Style::default(),
                            ));
                        }
                    }
                }
            }
            ListItem::new(Line::from(spans))
        })
        .collect();
    let list_title = if areas.list.width < 55 {
        format!(" Contenu · {} ", app.entries.len())
    } else {
        format!(
            " Contenu · {} élément(s) · {} dossier · {} script ",
            app.entries.len(),
            if app.icons { "📁" } else { "[D]" },
            if app.icons { "📜" } else { "[S]" }
        )
    };
    let list = List::new(items)
        .block(
            Block::default()
                .title(list_title)
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(if app.focus == Focus::Contents {
                    accent
                } else {
                    Style::default()
                }),
        )
        .highlight_style(if app.focus == Focus::Contents {
            Style::default().add_modifier(Modifier::BOLD | Modifier::REVERSED)
        } else {
            Style::default()
        })
        .highlight_symbol(if app.focus == Focus::Contents {
            "›"
        } else {
            " "
        });
    frame.render_stateful_widget(list, areas.list, &mut app.state);
    let description_title = if areas.description.width >= 44 {
        " Description · Pg↑/Pg↓ · [↑] [↓] "
    } else {
        " Description [↑] [↓] "
    };
    frame.render_widget(
        Block::default()
            .title(description_title)
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default()),
        areas.description,
    );
    if areas.description.width > 2 && areas.description.height > 2 {
        let inner = Rect::new(
            areas.description.x + 1,
            areas.description.y + 1,
            areas.description.width - 2,
            areas.description.height - 2,
        );
        let lines = wrap_description(&app.description_text(), usize::from(inner.width));
        app.description_scroll = app
            .description_scroll
            .min(lines.len().saturating_sub(usize::from(inner.height)));
        frame.render_widget(
            Paragraph::new(
                lines
                    .into_iter()
                    .skip(app.description_scroll)
                    .take(usize::from(inner.height))
                    .map(Line::raw)
                    .collect::<Vec<_>>(),
            ),
            inner,
        );
    }
    if let Some(panel) = areas.selection {
        frame.render_widget(
            Block::default()
                .title(format!(" Sélection · {} ", app.selected_scripts.len()))
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default()),
            panel,
        );
        if panel.width > 4 && panel.height > 3 {
            let inner = Rect::new(panel.x + 2, panel.y + 1, panel.width - 4, panel.height - 2);
            let detail_height = if inner.height >= 9 { 4 } else { 0 };
            let queue_height = inner.height.saturating_sub(detail_height);
            let mut lines = Vec::new();
            if app.selected_scripts.is_empty() {
                lines.push(Line::styled(
                    "Aucun script choisi",
                    Style::default().add_modifier(Modifier::BOLD),
                ));
                lines.push(Line::raw(""));
                lines.push(Line::raw("Cochez un script ou"));
                lines.push(Line::raw("utilisez Espace."));
            } else {
                let capacity = usize::from(queue_height);
                let shown = if app.selected_scripts.len() > capacity {
                    capacity.saturating_sub(1)
                } else {
                    capacity
                };
                for (index, entry) in app.selected_scripts.iter().take(shown).enumerate() {
                    lines.push(Line::from(vec![
                        Span::styled(
                            format!("{:>2}  ", index + 1),
                            Style::default().add_modifier(Modifier::BOLD),
                        ),
                        Span::raw(entry.name.as_str()),
                    ]));
                }
                if shown < app.selected_scripts.len() {
                    lines.push(Line::styled(
                        format!("+ {} autre(s) · Lancer", app.selected_scripts.len() - shown),
                        Style::default(),
                    ));
                }
            }
            frame.render_widget(
                Paragraph::new(lines),
                Rect::new(inner.x, inner.y, inner.width, queue_height),
            );
            if detail_height > 0 {
                let entry = app
                    .state
                    .selected()
                    .and_then(|index| app.entries.get(index));
                let mut details = vec![Line::styled(
                    "Élément actif",
                    Style::default().add_modifier(Modifier::BOLD),
                )];
                if let Some(entry) = entry {
                    details.push(Line::raw(entry.name.as_str()));
                    details.push(Line::raw(if entry.directory {
                        "Dossier · Entrée : ouvrir"
                    } else if is_script(entry) {
                        "Script · Entrée : ouvrir"
                    } else {
                        "Fichier non pris en charge"
                    }));
                } else {
                    details.push(Line::raw("Aucun élément"));
                }
                frame.render_widget(
                    Paragraph::new(details),
                    Rect::new(inner.x, inner.bottom() - 3, inner.width, 3),
                );
            }
        }
    }
    if app.entries.is_empty()
        && app.current.is_some()
        && areas.list.width > 2
        && areas.list.height > 2
    {
        frame.render_widget(
            Paragraph::new("Aucun fichier ni dossier trouvé.").style(Style::default()),
            Rect::new(areas.list.x + 1, areas.list.y + 1, areas.list.width - 2, 1),
        );
    }
    let compact = areas.batch_bar.width < 38;
    let batch_line = Line::from(vec![
        Span::raw(" "),
        Span::styled(
            if compact { "[Lancer]" } else { "[Lancer x]" },
            focused(app.focus == Focus::Controls && app.control_focus == 0),
        ),
        Span::raw(" "),
        Span::styled(
            if compact { "[Vider]" } else { "[Vider c]" },
            focused(app.focus == Focus::Controls && app.control_focus == 1),
        ),
        Span::raw(format!(
            "  {} script(s) en attente",
            app.selected_scripts.len()
        )),
    ]);
    let stop_line = Line::from(vec![
        Span::raw(" "),
        Span::styled(
            format!(
                "[{}] Arrêter si erreur (e)",
                if app.stop_on_error { "x" } else { " " }
            ),
            focused(app.focus == Focus::Controls && app.control_focus == 2),
        ),
    ]);
    frame.render_widget(Paragraph::new(vec![batch_line, stop_line]), areas.batch_bar);
    let actions = if editing {
        let compact = areas.footer.width < 20;
        Line::from(vec![
            Span::raw(" "),
            Span::styled(
                if compact { "[OK]" } else { "[Ouvrir]" },
                focused(app.auth_focus == 1),
            ),
            Span::raw(if compact { " " } else { "  " }),
            Span::styled("[Annuler]", focused(app.auth_focus == 2)),
        ])
    } else {
        let compact = areas.footer.width < 34;
        Line::from(vec![
            Span::raw(" "),
            Span::styled(
                "[Retour]",
                focused(app.focus == Focus::Controls && app.control_focus == 3),
            ),
            Span::raw(if compact { " " } else { "  " }),
            Span::styled(
                if compact { "[Maj]" } else { "[Actualiser]" },
                focused(app.focus == Focus::Controls && app.control_focus == 4),
            ),
            Span::raw(if compact { " " } else { "  " }),
            Span::styled(
                if areas.footer.width < 26 {
                    "[Quit]"
                } else {
                    "[Quitter]"
                },
                focused(app.focus == Focus::Controls && app.control_focus == 5),
            ),
        ])
    };
    let hint = if editing {
        if app.message.is_empty() {
            "Entrée : ouvrir · Tab : boutons · ←/→ : curseur"
        } else {
            app.message.as_str()
        }
    } else if app.focus == Focus::Controls {
        "←/→ : action · Entrée : valider · ↑ : fichiers"
    } else if app.focus == Focus::Filter {
        "Entrée : changer le filtre · ↓ : fichiers"
    } else if app.focus == Focus::Location {
        "Entrée : modifier l’adresse · ↓ : filtre"
    } else if app.focus == Focus::Sources {
        if areas.footer.width < 38 {
            "←/→ source · Entrée · ↓"
        } else {
            "←/→ : source  ·  Entrée : choisir  ·  ↓ : fichiers"
        }
    } else if areas.footer.width < 38 {
        "↑ en haut : sources · Espace"
    } else if areas.footer.width < 72 {
        "↑ en haut : sources · Espace : choisir"
    } else {
        "↑/↓ : fichiers · Espace : choisir · Entrée : ouvrir · i : icônes"
    };
    frame.render_widget(
        Paragraph::new(vec![
            actions,
            Line::styled(
                hint,
                if editing && !app.message.is_empty() {
                    Style::default().add_modifier(Modifier::BOLD)
                } else {
                    Style::default()
                },
            ),
        ]),
        areas.footer,
    );

    let input_prompt = match &app.mode {
        Mode::Username(_) => Some((" Connexion au dépôt ", "Identifiant", false)),
        Mode::Password(_, _) => Some((" Connexion au dépôt ", "Mot de passe", true)),
        _ => None,
    };
    if matches!(app.mode, Mode::ConfirmBatch) {
        let popup = batch_popup_area(frame.area());
        frame.render_widget(Clear, popup);
        frame.render_widget(
            Block::default()
                .title(" Confirmer la sélection ")
                .borders(Borders::ALL)
                .border_style(accent),
            popup,
        );
        if popup.width > 4 && popup.height >= 6 {
            let width = popup.width - 4;
            let visible = usize::from(popup.height.saturating_sub(5));
            let max_scroll = app.selected_scripts.len().saturating_sub(visible);
            app.batch_scroll = app.batch_scroll.min(max_scroll);
            let lines: Vec<Line> = app
                .selected_scripts
                .iter()
                .enumerate()
                .skip(app.batch_scroll)
                .take(visible)
                .map(|(i, entry)| {
                    Line::raw(format!(
                        "{}. {} · {}",
                        i + 1,
                        entry.name,
                        location_label(&entry.url)
                    ))
                })
                .collect();
            frame.render_widget(
                Paragraph::new(lines),
                Rect::new(popup.x + 2, popup.y + 1, width, visible as u16),
            );
            frame.render_widget(
                Paragraph::new(format!(
                    "[{}] Arrêter si erreur (e)",
                    if app.stop_on_error { "x" } else { " " }
                ))
                .style(focused(app.dialog_focus == 2)),
                Rect::new(popup.x + 2, popup.bottom() - 4, width, 1),
            );
            let (primary, cancel, _) = dialog_buttons(popup.width, false);
            let gap = " ";
            frame.render_widget(
                Paragraph::new(Line::from(vec![
                    Span::styled(primary, focused(app.dialog_focus == 0)),
                    Span::raw(gap),
                    Span::styled(cancel, focused(app.dialog_focus == 1)),
                    Span::raw("  ←/→ choix · Entrée · ↑/↓ liste"),
                ])),
                Rect::new(popup.x + 2, popup.bottom() - 2, width, 1),
            );
        }
    } else if let Some((title, label, secret)) = input_prompt {
        let popup = popup_area(frame.area());
        frame.render_widget(Clear, popup);
        frame.render_widget(
            Block::default()
                .title(title)
                .borders(Borders::ALL)
                .border_style(accent),
            popup,
        );
        let inner_width = popup.width.saturating_sub(4);
        if popup.height >= 4 && inner_width > 0 {
            let x = popup.x + 2;
            let y = popup.y + 1;
            frame.render_widget(
                Paragraph::new(label).style(Style::default().add_modifier(Modifier::BOLD)),
                Rect::new(x, y, inner_width, 1),
            );
            let (text, caret) = app.input.visible(inner_width as usize, secret);
            let padding =
                usize::from(inner_width).saturating_sub(UnicodeWidthStr::width(text.as_str()));
            frame.render_widget(
                Paragraph::new(format!("{text}{}", " ".repeat(padding)))
                    .style(Style::default().add_modifier(Modifier::UNDERLINED)),
                Rect::new(x, y + 1, inner_width, 1),
            );
            if app.auth_focus == 0 {
                frame.set_cursor_position((x + caret as u16, y + 1));
            }
            if popup.height >= 6 {
                let (primary, cancel, gap) = dialog_buttons(popup.width, true);
                frame.render_widget(
                    Paragraph::new(Line::from(vec![
                        Span::styled(primary, focused(app.auth_focus == 1)),
                        Span::raw(gap),
                        Span::styled(cancel, focused(app.auth_focus == 2)),
                        Span::raw("  Tab : choix"),
                    ])),
                    Rect::new(x, y + 3, inner_width, 1),
                );
            }
        }
    } else {
        let prompt = match &app.mode {
            Mode::Confirm(entry) => Some((
                " Confirmer l’exécution ",
                format!("{}\n\nExécuter ce script ?", location_label(&entry.url)),
            )),
            Mode::Message => Some((" Information ", app.message.clone())),
            _ => None,
        };
        if let Some((title, text)) = prompt {
            let popup = popup_area(frame.area());
            frame.render_widget(Clear, popup);
            frame.render_widget(
                Paragraph::new(text).wrap(Wrap { trim: false }).block(
                    Block::default()
                        .title(title)
                        .borders(Borders::ALL)
                        .border_style(accent),
                ),
                popup,
            );
            if matches!(app.mode, Mode::Message) && popup.width > 4 && popup.height >= 5 {
                frame.render_widget(
                    Paragraph::new("[Fermer]").style(focused(true)),
                    Rect::new(popup.x + 2, popup.bottom() - 2, popup.width - 4, 1),
                );
            }
            if matches!(app.mode, Mode::Confirm(_)) && popup.width > 4 && popup.height >= 5 {
                let (primary, cancel, gap) = dialog_buttons(popup.width, false);
                frame.render_widget(
                    Paragraph::new(Line::from(vec![
                        Span::styled(primary, focused(app.dialog_focus == 0)),
                        Span::raw(gap),
                        Span::styled(cancel, focused(app.dialog_focus == 1)),
                        Span::raw("   ←/→ : choisir · Entrée"),
                    ])),
                    Rect::new(popup.x + 2, popup.bottom() - 2, popup.width - 4, 1),
                );
            }
        }
    }
}

// Returning from script execution switches back to an empty alternate screen.
// Reset Ratatui's previous frame as well, otherwise it only paints changed cells.
pub fn draw_app<B: Backend>(terminal: &mut Terminal<B>, app: &mut App) -> io::Result<()> {
    if app.screen_needs_redraw {
        console::clear_screen(terminal)?;
        app.screen_needs_redraw = false;
    }
    app.update_descriptions();
    terminal
        .draw(|frame| draw(frame, app))
        .map_err(console::backend_error)?;
    Ok(())
}
