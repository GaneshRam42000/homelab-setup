use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};

use crate::app::App;

pub fn render(frame: &mut Frame, app: &App, area: Rect) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(10), Constraint::Min(0)])
        .split(area);

    let card_chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(chunks[0]);

    for (idx, status) in app.runtime_statuses.iter().enumerate() {
        let is_selected = idx == app.selected_runtime_idx;
        let is_active = app.active_runtime == Some(status.kind);

        let border_style = if is_selected {
            Style::default().fg(Color::Cyan)
        } else {
            Style::default().fg(Color::DarkGray)
        };

        let active_tag = if is_active { " [ACTIVE]" } else { "" };
        let title = format!(" {}{} ", status.kind.display_name(), active_tag);

        let version_line = match &status.version {
            Some(v) => Line::from(Span::styled(v.clone(), Style::default().fg(Color::Green))),
            None => Line::from(Span::styled(
                "Not installed",
                Style::default().fg(Color::LightRed),
            )),
        };

        let compose_line = match status.compose {
            Some(c) => Line::from(Span::styled(
                format!("Compose: {}", c.label()),
                Style::default().fg(Color::Green),
            )),
            None => Line::from(Span::styled(
                "Compose: not found",
                Style::default().fg(Color::Yellow),
            )),
        };

        let lines = vec![
            version_line,
            Line::from(""),
            compose_line,
            Line::from(""),
            Line::from(Span::styled(
                if is_active {
                    "Currently selected for compose actions"
                } else if status.is_installed() {
                    "Press Space/Enter to use this runtime"
                } else {
                    "Install/update arrives in Milestone 2"
                },
                Style::default().fg(Color::Gray),
            )),
        ];

        let card = Paragraph::new(lines).block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(border_style)
                .title(Span::styled(
                    title,
                    Style::default().add_modifier(Modifier::BOLD),
                )),
        );
        if idx < card_chunks.len() {
            frame.render_widget(card, card_chunks[idx]);
        }
    }

    let note = Paragraph::new(vec![
        Line::from(Span::styled(
            "Milestone 2 (queued next):",
            Style::default().fg(Color::Yellow),
        )),
        Line::from("  • Install / update Podman or Docker per distro (Debian/APT, Fedora/DNF, Arch/Pacman)"),
        Line::from("  • Service enablement check (systemctl status docker / podman.socket)"),
    ])
    .block(Block::default().borders(Borders::ALL).title(" Notes "));
    frame.render_widget(note, chunks[1]);
}
