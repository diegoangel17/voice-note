pub mod db;
pub mod engine;
pub mod ui;
pub mod utils;

use anyhow::Result;
use crossterm::{
    ExecutableCommand,
    event::{self, DisableBracketedPaste, EnableBracketedPaste, Event},
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use ratatui::prelude::*;
use std::io::stdout;
use ui::app::App;
use ui::events::*;
use ui::ui::ui;
use utils::estados_rag::estados_rag;
#[tokio::main]
async fn main() -> Result<()> {
    enable_raw_mode()?;
    let mut stdout = stdout();
    stdout.execute(EnterAlternateScreen)?;
    stdout.execute(EnableBracketedPaste)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let mut app = App::new().await;
    let mut should_quit = false;

    while !should_quit {
        terminal.draw(|f| ui(f, &mut app))?;

        estados_rag(&mut app);

        if event::poll(std::time::Duration::from_millis(16))? {
            match event::read()? {
                Event::Paste(content) => {
                    paste_mod(&mut app, &content);
                }

                Event::Key(key) => {
                    if key.kind == event::KeyEventKind::Press {
                        handle_key_events(key, &mut app, &mut should_quit);
                    }
                }
                _ => {}
            }
        }
    }

    terminal.backend_mut().execute(DisableBracketedPaste)?;
    disable_raw_mode()?;
    terminal.backend_mut().execute(LeaveAlternateScreen)?;
    Ok(())
}
