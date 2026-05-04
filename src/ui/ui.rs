use ratatui::{
    layout::{Constraint, Direction, Layout, Position},
    style::{Color, Modifier, Style},
    text::Line,
    widgets::{Block, Borders, List, ListItem, Paragraph, Wrap},
    Frame,
};
use crate::ui::app::{App, InputMode};

pub fn ui(f: &mut Frame, app: &mut App) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(0), Constraint::Length(3)].as_ref())
        .split(f.area());

    let main_chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(30), Constraint::Percentage(70)].as_ref())
        .split(chunks[0]);

    let left_chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)].as_ref())
        .split(main_chunks[0]);

    // RAG Sources (libros)
    let libros_items: Vec<ListItem> = app.libros.iter().enumerate().map(|(i, l)| {
        let prefix = if app.selected_sources.contains(&i) { "[x]" } else { "[ ]" };
        ListItem::new(format!("{} {}", prefix, l))
    }).collect();

    let border_style_rag = if app.active_pane == 0 { Style::default().fg(Color::Green) } else { Style::default() };
    let libros_list = List::new(libros_items)
        .block(Block::default().borders(Borders::ALL).title("RAG Sources").border_style(border_style_rag))
        .highlight_style(Style::default().add_modifier(Modifier::REVERSED));

    f.render_stateful_widget(libros_list, left_chunks[0], &mut app.libros_state);

    // Archivos
    let archivos_items: Vec<ListItem> = app.archivos.iter().enumerate().map(|(i, a)| {
        let prefix = if Some(i) == app.selected_file { "> " } else { "  " };
        ListItem::new(format!("{}{}", prefix, a))
    }).collect();

    let border_style_archivos = if app.active_pane == 1 { Style::default().fg(Color::Green) } else { Style::default() };
    let archivos_list = List::new(archivos_items)
        .block(Block::default().borders(Borders::ALL).title("Archivos").border_style(border_style_archivos))
        .highlight_style(Style::default().add_modifier(Modifier::REVERSED));

    f.render_stateful_widget(archivos_list, left_chunks[1], &mut app.archivos_state);

    // Chat / Log panel
    let log_text = app.messages.join("\n");
    let chat_panel = Paragraph::new(log_text)
        .block(Block::default().borders(Borders::ALL).title("Log / Chat"))
        .wrap(Wrap { trim: true });

    f.render_widget(chat_panel, main_chunks[1]);

    // Bottom panel (Input / Status)
    match app.mode {
        InputMode::Record => {
            let duration = if let Some(start) = app.recording_start {
                start.elapsed().as_secs()
            } else { 0 };
            
            let p = Paragraph::new(format!("🔴 GRABANDO {:02}:{:02} | Presiona ENTER para detener | ESC para cancelar", duration / 60, duration % 60))
                .block(Block::default().borders(Borders::ALL))
                .style(Style::default().fg(Color::Red));
            f.render_widget(p, chunks[1]);
        }
        InputMode::Review | InputMode::Insert => {
            let text = if app.mode == InputMode::Insert {
                &app.chat_input.content
            } else {
                app.current_transcription.as_deref().unwrap_or("")
            };
            let title = if app.mode == InputMode::Insert { "Editando (ESC -> Review)" } else { "Revisión (ENTER -> Aceptar, i -> Editar, ESC -> Descartar)" };
            let p = Paragraph::new(text.to_string())
                .block(Block::default().borders(Borders::ALL).title(title));
            f.render_widget(p, chunks[1]);
            
            if app.mode == InputMode::Insert {
                f.set_cursor_position(Position::new(chunks[1].x + 1 + app.chat_input.cursor_position as u16, chunks[1].y + 1));
            }
        }
        InputMode::Transcribing => {
            let p = Paragraph::new("⏳ Transcribiendo con whisper...")
                .block(Block::default().borders(Borders::ALL))
                .style(Style::default().fg(Color::Yellow));
            f.render_widget(p, chunks[1]);
        }
        InputMode::Processing => {
            let p = Paragraph::new("🧠 Procesando con Google AI...")
                .block(Block::default().borders(Borders::ALL))
                .style(Style::default().fg(Color::Magenta));
            f.render_widget(p, chunks[1]);
        }
        InputMode::Normal => {
            let auto_str = if app.auto_validate { "Auto ✓" } else { "Auto ✗" };
            let text = format!("Modo: Normal | {} | [r] Grabar | [m] Toggle Auto | [espacio] Select | [Tab] Cambiar Panel | [q] Salir", auto_str);
            let p = Paragraph::new(text)
                .block(Block::default().borders(Borders::ALL));
            f.render_widget(p, chunks[1]);
        }
    }
}
