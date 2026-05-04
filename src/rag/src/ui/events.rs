use crate::ui::app::{App, InputMode};
use crossterm::event::{self, KeyCode};

pub fn handle_key_events(key: event::KeyEvent, app: &mut App, should_quit: &mut bool) {
    match app.mode {
        InputMode::Insert => match key.code {
            KeyCode::Char(c) => app.chat_input.insert_char(c), // Nueva función en el impl
            KeyCode::Backspace => app.chat_input.delete_char_back(),
            KeyCode::Left => app.chat_input.move_left(),
            KeyCode::Right => app.chat_input.move_right(),
            KeyCode::Enter => app.send_message(),
            KeyCode::Esc => app.mode = InputMode::Normal,
            _ => {}
        },
        InputMode::Normal => match key.code {
            KeyCode::Char('i') => app.mode = InputMode::Insert,
            KeyCode::Char('a') => {
                app.mode = InputMode::AddBookPopup;
                app.popup_input.clear();
                app.popup_input.cursor_position = 0;
                app.popup_error_msg = None;
            }
            KeyCode::Char('j') => app.scroll_down(),
            KeyCode::Char('k') => app.scroll_up(),
            KeyCode::Down => app.next_libro(),
            KeyCode::Up => app.previous_libro(),
            KeyCode::Char(' ') => app.toggle_source(), // El "botón" de los libros
            KeyCode::Char('q') => *should_quit = true,
            _ => {}
        },
        InputMode::AddBookPopup => match key.code {
            KeyCode::Char(c) => app.popup_input.insert_char(c),
            KeyCode::Backspace => app.popup_input.delete_char_back(),
            KeyCode::Left => app.popup_input.move_left(),
            KeyCode::Right => app.popup_input.move_right(),
            KeyCode::Enter => app.confirm_popup(),
            KeyCode::Esc => {
                app.mode = InputMode::Normal;
                app.popup_error_msg = None;
                app.popup_input.clear();
                app.popup_input.cursor_position = 0;
            }
            _ => {}
        },
    }
}

pub fn paste_mod(app: &mut App, content: &String) {
    // Limpiamos posibles saltos de línea molestos del pegado
    let cleaned_content = content.replace(['\n', '\r'], "");
    match app.mode {
        InputMode::Insert => {
            app.chat_input.insert_str(&cleaned_content);
        }
        InputMode::AddBookPopup => {
            // Hacemos lo mismo para el popup
            app.popup_input.insert_str(&cleaned_content);
        }
        _ => {}
    }
}
