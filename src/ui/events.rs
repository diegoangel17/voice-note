use crossterm::event::{KeyCode, KeyEvent};
use crate::ui::app::{App, InputMode};
use crate::orchestrator;

pub fn handle_key_events(key: KeyEvent, app: &mut App, should_quit: &mut bool) {
    match app.mode {
        InputMode::Normal => match key.code {
            KeyCode::Char('q') => *should_quit = true,
            KeyCode::Char('r') => orchestrator::start_recording(app),
            KeyCode::Char('j') => navegar_abajo(app),
            KeyCode::Char('k') => navegar_arriba(app),
            KeyCode::Char(' ') => toggle_seleccion(app),
            KeyCode::Char('m') => app.auto_validate = !app.auto_validate,
            KeyCode::Tab => cambiar_panel_activo(app),
            _ => {}
        },
        InputMode::Record => match key.code {
            KeyCode::Enter => orchestrator::stop_recording(app),
            KeyCode::Esc => orchestrator::cancel_recording(app),
            _ => {}
        },
        InputMode::Review => match key.code {
            KeyCode::Enter => orchestrator::accept_and_send(app),
            KeyCode::Char('i') => {
                app.mode = InputMode::Insert;
                if let Some(t) = &app.current_transcription {
                    app.chat_input.content = t.clone();
                    app.chat_input.cursor_position = t.chars().count();
                }
            }
            KeyCode::Esc => {
                app.mode = InputMode::Normal;
                app.current_transcription = None;
            }
            _ => {}
        },
        InputMode::Insert => match key.code {
            KeyCode::Esc => {
                app.mode = InputMode::Review;
                app.current_transcription = Some(app.chat_input.content.clone());
            }
            KeyCode::Char(c) => app.chat_input.insert_char(c),
            KeyCode::Backspace => app.chat_input.delete_char_back(),
            KeyCode::Left => app.chat_input.move_left(),
            KeyCode::Right => app.chat_input.move_right(),
            _ => {}
        },
        InputMode::Transcribing | InputMode::Processing => {
            // Bloquear input
        }
    }
}

fn navegar_abajo(app: &mut App) {
    if app.active_pane == 0 {
        let i = match app.libros_state.selected() {
            Some(i) => {
                if i >= app.libros.len().saturating_sub(1) { 0 } else { i + 1 }
            }
            None => 0,
        };
        app.libros_state.select(Some(i));
    } else {
        let i = match app.archivos_state.selected() {
            Some(i) => {
                if i >= app.archivos.len().saturating_sub(1) { 0 } else { i + 1 }
            }
            None => 0,
        };
        app.archivos_state.select(Some(i));
    }
}

fn navegar_arriba(app: &mut App) {
    if app.active_pane == 0 {
        let i = match app.libros_state.selected() {
            Some(i) => {
                if i == 0 { app.libros.len().saturating_sub(1) } else { i - 1 }
            }
            None => 0,
        };
        app.libros_state.select(Some(i));
    } else {
        let i = match app.archivos_state.selected() {
            Some(i) => {
                if i == 0 { app.archivos.len().saturating_sub(1) } else { i - 1 }
            }
            None => 0,
        };
        app.archivos_state.select(Some(i));
    }
}

fn toggle_seleccion(app: &mut App) {
    if app.active_pane == 0 {
        if let Some(i) = app.libros_state.selected() {
            if app.selected_sources.contains(&i) {
                app.selected_sources.remove(&i);
            } else {
                app.selected_sources.insert(i);
            }
        }
    } else {
        if let Some(i) = app.archivos_state.selected() {
            if app.selected_file == Some(i) {
                app.selected_file = None;
            } else {
                app.selected_file = Some(i);
            }
        }
    }
}

fn cambiar_panel_activo(app: &mut App) {
    app.active_pane = if app.active_pane == 0 { 1 } else { 0 };
}
