use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Wrap};

use crate::app::Modal;

pub fn render(frame: &mut Frame, modal: &Modal) {
    let area = centered_rect(68, 42, frame.area());
    frame.render_widget(Clear, area);

    match modal {
        Modal::Confirm(spec) => {
            let mut lines = vec![
                Line::from(Span::styled(
                    &spec.label,
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD),
                )),
                Line::from(""),
                Line::from(vec![
                    Span::styled("Command: ", Style::default().fg(Color::DarkGray)),
                    Span::styled(spec.display(), Style::default().fg(Color::Yellow)),
                ]),
            ];
            if spec.needs_sudo {
                lines.push(Line::from(Span::styled(
                    "Requires sudo (will temporarily suspend the TUI).",
                    Style::default().fg(Color::LightRed),
                )));
            }
            lines.push(Line::from(""));
            lines.push(Line::from("Press y/Enter to run, or n/Esc to cancel."));

            let widget = Paragraph::new(lines)
                .wrap(Wrap { trim: false })
                .block(
                    Block::default()
                        .borders(Borders::ALL)
                        .border_style(Style::default().fg(Color::Yellow))
                        .title(" Confirm Command "),
                );
            frame.render_widget(widget, area);
        }
        Modal::Input {
            title,
            prompt,
            buffer,
            ..
        } => {
            let lines = vec![
                Line::from(prompt.clone()),
                Line::from(""),
                Line::from(Span::styled(
                    format!("> {buffer}_"),
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD),
                )),
                Line::from(""),
                Line::from(Span::styled(
                    "Enter: apply   Esc: cancel",
                    Style::default().fg(Color::DarkGray),
                )),
            ];
            let widget = Paragraph::new(lines)
                .wrap(Wrap { trim: false })
                .block(
                    Block::default()
                        .borders(Borders::ALL)
                        .border_style(Style::default().fg(Color::Cyan))
                        .title(format!(" {title} ")),
                );
            frame.render_widget(widget, area);
        }
        Modal::ConfirmDiscardQuit => {
            let lines = vec![
                Line::from(Span::styled(
                    "You have unsaved .env changes.",
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::BOLD),
                )),
                Line::from(""),
                Line::from("Press y to discard and quit, or n/Esc to go back and save with 'w'."),
            ];
            let widget = Paragraph::new(lines).block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(Color::Yellow))
                    .title(" Unsaved Changes "),
            );
            frame.render_widget(widget, area);
        }
        Modal::Error(msg) => {
            let lines = vec![
                Line::from(Span::styled(msg.clone(), Style::default().fg(Color::LightRed))),
                Line::from(""),
                Line::from("Press any key to dismiss."),
            ];
            let widget = Paragraph::new(lines)
                .wrap(Wrap { trim: false })
                .block(
                    Block::default()
                        .borders(Borders::ALL)
                        .border_style(Style::default().fg(Color::LightRed))
                        .title(" Error "),
                );
            frame.render_widget(widget, area);
        }
        Modal::Help => {
            let lines = vec![
                Line::from(Span::styled(
                    "Global",
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD),
                )),
                Line::from("  1-5 / Tab / Shift+Tab   Switch tabs"),
                Line::from("  [ / ]                   Cycle Repository/<version>/"),
                Line::from("  b                       Set global BASE_DATA_DIR override"),
                Line::from("  d                       Toggle dry-run preview mode"),
                Line::from("  R                       Rescan repo and runtimes"),
                Line::from("  q                       Quit"),
                Line::from(""),
                Line::from(Span::styled(
                    "Services",
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD),
                )),
                Line::from("  u/x/r/p/v/l/D           up -d / stop / restart / pull / config / logs / down"),
                Line::from("  P                       List all containers (ps -a)"),
                Line::from("  Enter                   Open service in Env Editor"),
                Line::from(""),
                Line::from(Span::styled(
                    "Env Editor",
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD),
                )),
                Line::from("  i / Enter / a / x / w   init / edit / add / delete / save"),
                Line::from("  s / B                   toggle secrets / apply BASE_DATA_DIR"),
            ];
            let widget = Paragraph::new(lines).block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(Color::Cyan))
                    .title(" Keybindings (press any key to close) "),
            );
            frame.render_widget(widget, area);
        }
    }
}

fn centered_rect(percent_x: u16, percent_y: u16, area: Rect) -> Rect {
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(area);

    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(vertical[1])[1]
}
