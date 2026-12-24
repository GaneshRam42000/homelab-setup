use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph, Wrap};

use crate::app::App;

pub fn render(frame: &mut Frame, app: &App, area: Rect) {
    let title = format!(
        " Logs ({} lines, follow: {}) ",
        app.logs.len(),
        if app.log_autoscroll { "ON" } else { "OFF" }
    );
    let inner_height = area.height.saturating_sub(2) as usize;
    let total = app.logs.len();

    let scroll = if app.log_autoscroll {
        total.saturating_sub(inner_height)
    } else {
        app.log_scroll.min(total.saturating_sub(1))
    };

    let lines: Vec<Line> = app
        .logs
        .iter()
        .skip(scroll)
        .take(inner_height.max(1))
        .map(|entry| {
            let style = if entry.is_meta {
                Style::default().fg(Color::Cyan)
            } else if entry.is_stderr {
                Style::default().fg(Color::LightRed)
            } else {
                Style::default().fg(Color::White)
            };
            Line::from(Span::styled(entry.text.clone(), style))
        })
        .collect();

    let widget = Paragraph::new(lines)
        .wrap(Wrap { trim: false })
        .block(Block::default().borders(Borders::ALL).title(title));
    frame.render_widget(widget, area);
}
