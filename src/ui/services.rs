use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem, ListState, Paragraph, Wrap};

use crate::app::App;

pub fn render(frame: &mut Frame, app: &App, area: Rect) {
    let chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(36), Constraint::Percentage(64)])
        .split(area);

    let items: Vec<ListItem> = app
        .projects
        .iter()
        .map(|p| {
            let (badge, color) = if p.env_path.is_none() {
                ("no .env", Color::Yellow)
            } else if let Some(audit) = app.env_audits.get(&p.name) {
                let n = audit.issue_count();
                if n > 0 {
                    ("env !", Color::LightRed)
                } else {
                    ("ready", Color::Green)
                }
            } else {
                ("ready", Color::Green)
            };

            let conflict_mark = if app.port_conflicts.values().any(|v| v.contains(&p.name)) {
                " [port!]"
            } else {
                ""
            };

            ListItem::new(Line::from(vec![
                Span::styled(format!("{:<14} ", p.name), Style::default().fg(Color::White)),
                Span::styled(format!("[{badge}]"), Style::default().fg(color)),
                Span::styled(conflict_mark, Style::default().fg(Color::Magenta)),
            ]))
        })
        .collect();

    let list_title = format!(
        " Services ({})  [ / ] version ",
        app.projects.len()
    );
    let list = List::new(items)
        .block(Block::default().borders(Borders::ALL).title(list_title))
        .highlight_style(
            Style::default()
                .bg(Color::DarkGray)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("▶ ");

    let mut state = ListState::default();
    if !app.projects.is_empty() {
        state.select(Some(app.selected_project));
    }
    frame.render_stateful_widget(list, chunks[0], &mut state);

    render_details(frame, app, chunks[1]);
}

fn render_details(frame: &mut Frame, app: &App, area: Rect) {
    let Some(project) = app.current_project() else {
        let empty = Paragraph::new("No services found in the selected Repository version.")
            .block(Block::default().borders(Borders::ALL).title(" Details "));
        frame.render_widget(empty, area);
        return;
    };

    let mut lines = vec![
        Line::from(vec![
            Span::styled("Service: ", Style::default().fg(Color::DarkGray)),
            Span::styled(
                &project.name,
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(format!("Compose: {}", project.file_path.display())),
        Line::from(format!(
            ".env:    {}",
            project
                .env_path
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "missing (press Enter then 'i' to create)".into())
        )),
        Line::from(format!(
            "Example: {}",
            project
                .env_example_path
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "none".into())
        )),
        Line::from(""),
        Line::from(vec![
            Span::styled("Ports: ", Style::default().fg(Color::DarkGray)),
            Span::raw(if project.host_ports.is_empty() {
                "none declared".to_string()
            } else {
                project.host_ports.join(", ")
            }),
        ]),
    ];

    let conflicts = app.conflicts_for_project(&project.name);
    if !conflicts.is_empty() {
        lines.push(Line::from(Span::styled(
            format!("Port conflicts: {}", conflicts.join(" | ")),
            Style::default().fg(Color::Magenta),
        )));
    }

    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::styled("Compose env refs: ", Style::default().fg(Color::DarkGray)),
        Span::raw(if project.referenced_vars.is_empty() {
            "none".to_string()
        } else {
            project.referenced_vars.join(", ")
        }),
    ]));

    if let Some(audit) = app.env_audits.get(&project.name) {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            "Env audit:",
            Style::default().add_modifier(Modifier::BOLD),
        )));
        if audit.missing_from_env.is_empty()
            && audit.placeholders.is_empty()
            && audit.extra_in_env.is_empty()
        {
            lines.push(Line::from(Span::styled(
                "  ✓ All variables look clean.",
                Style::default().fg(Color::Green),
            )));
        } else {
            if !audit.missing_from_env.is_empty() {
                lines.push(Line::from(Span::styled(
                    format!("  Missing: {}", audit.missing_from_env.join(", ")),
                    Style::default().fg(Color::LightRed),
                )));
            }
            if !audit.placeholders.is_empty() {
                lines.push(Line::from(Span::styled(
                    format!("  Placeholders/empty: {}", audit.placeholders.join(", ")),
                    Style::default().fg(Color::Yellow),
                )));
            }
            if !audit.extra_in_env.is_empty() {
                lines.push(Line::from(Span::styled(
                    format!("  Extra (unused): {}", audit.extra_in_env.join(", ")),
                    Style::default().fg(Color::Gray),
                )));
            }
        }
    }

    let widget = Paragraph::new(lines)
        .wrap(Wrap { trim: false })
        .block(Block::default().borders(Borders::ALL).title(" Details "));
    frame.render_widget(widget, area);
}
