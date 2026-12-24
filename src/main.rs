mod app;
mod env_manager;
mod host;
mod repo_management;
mod runner;
mod runtime;
mod ui;

use std::io;
use std::path::PathBuf;
use std::time::Duration;

use crossterm::event::{self, Event, KeyEventKind};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use ratatui::DefaultTerminal;

use app::App;

fn install_panic_hook() {
    let original = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), LeaveAlternateScreen);
        original(info);
    }));
}

fn run_interactive_handoff(
    terminal: &mut DefaultTerminal,
    app: &mut App,
    spec: &runner::CommandSpec,
) -> io::Result<()> {
    let _ = disable_raw_mode();
    let _ = execute!(io::stdout(), LeaveAlternateScreen);
    terminal.show_cursor()?;

    let status_text = match runner::run_interactive(spec, Some(&app.last_interactive_log)) {
        Ok(status) => format!("exit {status}"),
        Err(err) => format!("error: {err}"),
    };

    enable_raw_mode()?;
    execute!(io::stdout(), EnterAlternateScreen)?;
    terminal.clear()?;

    app.ingest_interactive_log(spec, &status_text);
    Ok(())
}

fn main() -> io::Result<()> {
    install_panic_hook();
    let mut terminal = ratatui::init();
    let mut app = App::new(PathBuf::from("Repository"));

    let result = (|| -> io::Result<()> {
        loop {
            app.drain_runner_events();
            terminal.draw(|frame| ui::draw(frame, &app))?;

            if let Some(spec) = app.pending_interactive.take() {
                run_interactive_handoff(&mut terminal, &mut app, &spec)?;
                continue;
            }

            if app.should_quit {
                break;
            }

            if event::poll(Duration::from_millis(120))?
                && let Event::Key(key) = event::read()?
                && key.kind == KeyEventKind::Press
            {
                app.handle_key(key);
            }
        }
        Ok(())
    })();

    ratatui::restore();
    result
}
