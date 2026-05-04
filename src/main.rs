mod asr;
mod config;
mod google_ai;
mod orchestrator;
mod output;
mod prompts;
mod rag;
mod ui;

use crossterm::{
    event::{self, DisableBracketedPaste, EnableBracketedPaste, Event, KeyEventKind},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{backend::CrosstermBackend, Terminal};
use std::io::stdout;
use std::time::Duration;
use crate::ui::app::{AppAction, InputMode};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    enable_raw_mode()?;
    execute!(stdout(), EnterAlternateScreen, EnableBracketedPaste)?;
    let mut terminal = Terminal::new(CrosstermBackend::new(stdout()))?;
    
    // We expect App::new() to return anyhow::Result<App>
    let mut app = match ui::app::App::new().await {
        Ok(a) => a,
        Err(e) => {
            disable_raw_mode()?;
            execute!(stdout(), LeaveAlternateScreen, DisableBracketedPaste)?;
            eprintln!("Error al inicializar la aplicación: {}", e);
            return Err(e);
        }
    };
    
    let mut should_quit = false;

    while !should_quit {
        terminal.draw(|f| ui::ui::ui(f, &mut app))?;
        
        // Drenar canal async
        while let Ok(action) = app.action_rx.try_recv() {
            match action {
                AppAction::RecordingStopped => orchestrator::start_transcription(&mut app),
                AppAction::TranscriptionReady(t) => orchestrator::handle_transcription(&mut app, t),
                AppAction::AiResponseReady(r) => orchestrator::handle_ai_response(&mut app, r),
                AppAction::AiError(e) => { 
                    app.messages.push(format!("❌ {}", e)); 
                    app.mode = InputMode::Normal; 
                }
                AppAction::Log(msg) => {
                    app.messages.push(msg);
                }
            }
        }

        if event::poll(Duration::from_millis(16))? {
            if let Event::Key(key) = event::read()? {
                if key.kind == KeyEventKind::Press {
                    ui::events::handle_key_events(key, &mut app, &mut should_quit);
                }
            }
        }
    }

    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen, DisableBracketedPaste)?;
    Ok(())
}
