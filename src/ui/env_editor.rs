use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Cell, Paragraph, Row, Table, TableState};

use crate::app::App;
use crate::env_manager;

pub fn render(frame: &mut Frame, app: &App, area: Rect) {
    let Some(project) = app.current_project() else {
        let empty = Paragraph::new("Select a service first.")
            .block(Block::default().borders(Borders::ALL).title(" Env Editor "));
        frame.render_widget(empty, area);
        return;
    };

    let Some(env) = &app.env_file else {
        let lines = vec![
            Line::from(format!("Service: {}", project.name)),
            Line::from(""),
            Line::from(Span::styled(
                "No .env file exists yet for this service.",
                Style::default().fg(Color::Yellow),
            )),
            Line::from("Press 'i' to initialize .env from .env.example (or create an empty .env)."),
        ];
        let widget = Paragraph::new(lines).block(
            Block::default()
                .borders(Borders::ALL)
                .title(" Env Editor "),
        );
        frame.render_widget(widget, area);
        return;
    };

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(0), Constraint::Length(3)])
        .split(area);

    let dirty_badge = if app.env_dirty { " [UNSAVED]" } else { "" };
    let title = format!(
        " {} — {} ({}){} ",
        project.name,
        env.path.display(),
        if app.show_secrets {
            "secrets shown"
        } else {
            "secrets masked"
        },
        dirty_badge
    );

    let entries = env.entries();
    let rows: Vec<Row> = entries
        .iter()
        .map(|(_, key, val)| {
            let is_secret = env_manager::is_secret_key(key);
            let shown_val = if is_secret && !app.show_secrets {
                env_manager::mask_value(val)
            } else {
                (*val).to_string()
            };

            let (status, status_color) = if val.trim().is_empty() || val.trim() == "CHANGE_ME" {
                ("PLACEHOLDER", Color::Yellow)
            } else if app.env_audit.extra_in_env.iter().any(|k| k == key) {
                ("EXTRA", Color::Gray)
            } else if is_secret {
                ("SECRET", Color::Magenta)
            } else {
                ("OK", Color::Green)
            };

            let hint = env_manager::podman_docker_hint(key, val)
                .map(|h| h.to_string())
                .or_else(|| {
                    env_manager::rewrite_base_dir(val, &app.base_data_dir)
                        .filter(|rewritten| rewritten != *val)
                        .map(|r| format!("→ {r}"))
                })
                .unwrap_or_default();

            Row::new(vec![
                Cell::from((*key).to_string()),
                Cell::from(shown_val),
                Cell::from(status).style(Style::default().fg(status_color)),
                Cell::from(hint).style(Style::default().fg(Color::DarkGray)),
            ])
        })
        .collect();

    let table = Table::new(
        rows,
        [
            Constraint::Length(28),
            Constraint::Percentage(38),
            Constraint::Length(12),
            Constraint::Percentage(30),
        ],
    )
    .header(
        Row::new(vec!["KEY", "VALUE", "STATUS", "HINT / BASE_DATA_DIR"])
            .style(
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            )
            .bottom_margin(0),
    )
    .block(Block::default().borders(Borders::ALL).title(title))
    .row_highlight_style(
        Style::default()
            .bg(Color::DarkGray)
            .add_modifier(Modifier::BOLD),
    )
    .highlight_symbol("▶ ");

    let mut state = TableState::default();
    if !entries.is_empty() {
        state.select(Some(app.env_selected_row));
    }
    frame.render_stateful_widget(table, chunks[0], &mut state);

    let missing_line = if app.env_audit.missing_from_env.is_empty() {
        Line::from(Span::styled(
            "All keys from .env.example and docker-compose.yaml are present.",
            Style::default().fg(Color::Green),
        ))
    } else {
        Line::from(vec![
            Span::styled("Missing keys: ", Style::default().fg(Color::LightRed)),
            Span::raw(app.env_audit.missing_from_env.join(", ")),
            Span::styled("  (press 'a' to add)", Style::default().fg(Color::DarkGray)),
        ])
    };
    let summary = Paragraph::new(missing_line)
        .block(Block::default().borders(Borders::ALL).title(" Audit "));
    frame.render_widget(summary, chunks[1]);
}
