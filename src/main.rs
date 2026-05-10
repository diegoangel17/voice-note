mod asr;
mod config;
mod google_ai;
mod orchestrator;
mod output;
mod prompts;
mod rag;
mod setup;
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
                AppAction::RecordingStopped => {
                    // Solo transcribir si la grabación no fue cancelada (mode sigue siendo Record)
                    if app.mode == InputMode::Record {
                        orchestrator::start_transcription(&mut app);
                    }
                }
                AppAction::SegmentPaused => orchestrator::on_segment_paused(&mut app),
                AppAction::TranscriptionReady(t) => orchestrator::handle_transcription(&mut app, t),
                AppAction::AiResponseReady(r) => orchestrator::handle_ai_response(&mut app, r),
                AppAction::AiError(e) => { 
                    app.messages.push(format!("❌ {}", e)); 
                    app.mode = InputMode::Normal; 
                }
                AppAction::Log(msg) => {
                    app.messages.push(msg);
                }
                AppAction::IngestCompletado(table_name) => {
                    app.messages.push(format!("✅ PDF indexado: {}", table_name));
                    app.is_processing = false;
                    if !app.libros.contains(&table_name) {
                        app.libros.push(table_name);
                        if app.libros_state.selected().is_none() {
                            app.libros_state.select(Some(0));
                        }
                    }
                }
                AppAction::IngestError(e) => {
                    app.messages.push(format!("❌ Error de ingesta: {}", e));
                    app.is_processing = false;
                }
                AppAction::EmbedderListo(embedder) => {
                    app.messages.push("✅ Modelo embeddings listo. RAG e ingesta de PDF activados.".to_string());
                    app.embedder = Some(embedder);
                }
                AppAction::WhisperModelListo(path) => {
                    app.messages.push("✅ Modelo Whisper listo.".to_string());
                    app.whisper_model_path = Some(path);
                }
            }
        }

        if event::poll(Duration::from_millis(16))? {
            match event::read()? {
                Event::Key(key) if key.kind == KeyEventKind::Press => {
                    ui::events::handle_key_events(key, &mut app, &mut should_quit);
                }
                Event::Paste(s) => {
                    use crate::ui::app::InputMode;
                    match app.mode {
                        InputMode::Insert => app.chat_input.insert_str(&s),
                        InputMode::AddBookPopup | InputMode::AddKeyPopup => {
                            app.popup_input.insert_str(&s.replace(['\n', '\r'], ""));
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
    }

    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen, DisableBracketedPaste)?;
    Ok(())
}
