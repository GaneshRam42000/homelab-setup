mod env_editor;
mod logs;
mod modals;
mod runtime;
mod services;

use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph, Tabs};

use crate::app::{App, Tab};

pub fn draw(frame: &mut Frame, app: &App) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Length(3),
            Constraint::Min(0),
            Constraint::Length(1),
        ])
        .split(frame.area());

    render_header(frame, app, chunks[0]);
    render_tabs(frame, app, chunks[1]);

    match app.tab {
        Tab::Services => services::render(frame, app, chunks[2]),
        Tab::EnvEditor => env_editor::render(frame, app, chunks[2]),
        Tab::Runtime => runtime::render(frame, app, chunks[2]),
        Tab::Host => render_host_placeholder(frame, app, chunks[2]),
        Tab::Logs => logs::render(frame, app, chunks[2]),
    }

    render_footer(frame, app, chunks[3]);

    if let Some(modal) = &app.modal {
        modals::render(frame, modal);
    }
}

fn render_header(frame: &mut Frame, app: &App, area: Rect) {
    let version = app.current_version().unwrap_or("none");
    let rt_label = match app.active_runtime_status() {
        Some(s) => match s.compose {
            Some(c) => format!("{} ({})", s.kind.display_name(), c.label()),
            None => format!("{} (no compose)", s.kind.display_name()),
        },
        None => "none".to_string(),
    };

    let mut spans = vec![
        Span::styled(
            " homelab-setup ",
            Style::default()
                .fg(Color::Black)
                .bg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw("  "),
        Span::styled("Repo: ", Style::default().fg(Color::DarkGray)),
        Span::styled(version, Style::default().fg(Color::White)),
        Span::raw("  |  "),
        Span::styled("Runtime: ", Style::default().fg(Color::DarkGray)),
        Span::styled(rt_label, Style::default().fg(Color::Green)),
        Span::raw("  |  "),
        Span::styled("Host: ", Style::default().fg(Color::DarkGray)),
        Span::styled(
            app.host_info.family.label(),
            Style::default().fg(Color::Magenta),
        ),
        Span::raw("  |  "),
        Span::styled("BASE: ", Style::default().fg(Color::DarkGray)),
        Span::styled(&app.base_data_dir, Style::default().fg(Color::Yellow)),
    ];

    if app.dry_run {
        spans.push(Span::raw("  "));
        spans.push(Span::styled(
            " DRY-RUN ",
            Style::default()
                .fg(Color::Black)
                .bg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        ));
    }

    if let Some(task) = &app.running_task {
        spans.push(Span::raw("  "));
        spans.push(Span::styled(
            format!(" RUNNING: {task} "),
            Style::default()
                .fg(Color::Black)
                .bg(Color::LightBlue)
                .add_modifier(Modifier::BOLD),
        ));
    }

    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn render_tabs(frame: &mut Frame, app: &App, area: Rect) {
    let titles: Vec<Line> = Tab::ALL
        .iter()
        .map(|t| {
            let style = if *t == app.tab {
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(Color::Gray)
            };
            Line::from(Span::styled(t.title(), style))
        })
        .collect();

    let selected = Tab::ALL.iter().position(|t| *t == app.tab).unwrap_or(0);
    let tabs = Tabs::new(titles)
        .select(selected)
        .block(Block::default().borders(Borders::ALL))
        .highlight_style(
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
        );
    frame.render_widget(tabs, area);
}

fn render_host_placeholder(frame: &mut Frame, app: &App, area: Rect) {
    let lines = vec![
        Line::from(Span::styled(
            format!("Detected OS: {}", app.host_info.pretty_name),
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        )),
        Line::from(format!("Distro family: {}", app.host_info.family.label())),
        Line::from(""),
        Line::from(Span::styled(
            "Milestone 2 (queued next):",
            Style::default().fg(Color::Yellow),
        )),
        Line::from("  • Package refresh / system upgrade (apt, dnf, pacman)"),
        Line::from("  • System cleanup & host resource summary (kernel, uptime, memory, disk)"),
        Line::from("  • Interactive sudo execution with full transcript captured to Logs"),
    ];
    let widget = Paragraph::new(lines).block(
        Block::default()
            .borders(Borders::ALL)
            .title(" Host Management "),
    );
    frame.render_widget(widget, area);
}

fn render_footer(frame: &mut Frame, app: &App, area: Rect) {
    let chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(62), Constraint::Percentage(38)])
        .split(area);

    let hints = Paragraph::new(Line::from(Span::styled(
        format!(" {}", app.footer_hint()),
        Style::default().fg(Color::DarkGray),
    )));
    let status = Paragraph::new(Line::from(Span::styled(
        format!("{} ", app.status_message),
        Style::default().fg(Color::Yellow),
    )))
    .alignment(ratatui::layout::Alignment::Right);

    frame.render_widget(hints, chunks[0]);
    frame.render_widget(status, chunks[1]);
}
