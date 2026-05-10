use ratatui::{
    layout::{Constraint, Direction, Layout, Position, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span, Text},
    widgets::{Block, Borders, Clear, List, ListItem, Paragraph, Wrap},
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
        .block(Block::default().borders(Borders::ALL).title("Archivos .md").border_style(border_style_archivos))
        .highlight_style(Style::default().add_modifier(Modifier::REVERSED));

    f.render_stateful_widget(archivos_list, left_chunks[1], &mut app.archivos_state);

    // Chat / Log panel
    let log_text = app.messages.join("\n");
    let border_style_log = if app.active_pane == 2 { Style::default().fg(Color::Green) } else { Style::default() };
    let chat_panel = Paragraph::new(log_text)
        .block(Block::default().borders(Borders::ALL).title("Log / Chat").border_style(border_style_log))
        .wrap(Wrap { trim: true })
        .scroll((app.scroll, 0));

    f.render_widget(chat_panel, main_chunks[1]);

    // Bottom panel (Input / Status)
    match app.mode {
        InputMode::Record => {
            let duration = if let Some(start) = app.recording_start {
                start.elapsed().as_secs()
            } else { 0 };

            let (icon, label, color) = if app.is_paused {
                ("⏸", "PAUSADO", Color::Yellow)
            } else {
                ("🔴", "GRABANDO", Color::Red)
            };

            let p = Paragraph::new(format!(
                "{} {} {:02}:{:02} | ENTER detener | [p] pausar/reanudar | ESC cancelar",
                icon, label, duration / 60, duration % 60
            ))
                .block(Block::default().borders(Borders::ALL))
                .style(Style::default().fg(color));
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
            let ingest_str = if app.is_processing { "  ⏳ Indexando PDF..." } else { "" };
            let text = format!("{}{}  [h] Ayuda", auto_str, ingest_str);
            let p = Paragraph::new(text)
                .block(Block::default().borders(Borders::ALL));
            f.render_widget(p, chunks[1]);
        }
        InputMode::AddBookPopup | InputMode::AddKeyPopup => {
            let p = Paragraph::new("Esc  Cerrar")
                .block(Block::default().borders(Borders::ALL));
            f.render_widget(p, chunks[1]);
        }
        InputMode::Help => {
            let p = Paragraph::new("Esc / h  Cerrar ayuda")
                .block(Block::default().borders(Borders::ALL));
            f.render_widget(p, chunks[1]);
        }
    }

    if app.mode == InputMode::Help {
        render_help(f);
    }

    if app.mode == InputMode::AddKeyPopup {
        let area = centered_rect(60, 7, f.area());
        f.render_widget(Clear, area);

        let block = Block::default()
            .title(" Añadir Gemini API Key ")
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::Cyan));
        let inner_area = block.inner(area);
        f.render_widget(block, area);

        let popup_chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(1),
                Constraint::Min(0),
                Constraint::Length(1),
            ])
            .split(inner_area);

        let input_widget = Paragraph::new(app.popup_input.content.as_str())
            .style(Style::default().fg(Color::Cyan));
        f.render_widget(input_widget, popup_chunks[0]);

        f.set_cursor_position(Position::new(
            popup_chunks[0].x + app.popup_input.cursor_position as u16,
            popup_chunks[0].y,
        ));

        if let Some(ref err) = app.popup_error_msg {
            let err_widget =
                Paragraph::new(err.as_str()).style(Style::default().fg(Color::Red));
            f.render_widget(err_widget, popup_chunks[2]);
        }
    }

    if app.mode == InputMode::AddBookPopup {
        let area = centered_rect(60, 7, f.area());
        f.render_widget(Clear, area);

        let block = Block::default()
            .title(" Añadir PDF (ruta completa, soporta ~/) ")
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::Yellow));
        let inner_area = block.inner(area);
        f.render_widget(block, area);

        let popup_chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(1),
                Constraint::Min(0),
                Constraint::Length(1),
            ])
            .split(inner_area);

        let input_widget = Paragraph::new(app.popup_input.content.as_str())
            .style(Style::default().fg(Color::Yellow));
        f.render_widget(input_widget, popup_chunks[0]);

        f.set_cursor_position(Position::new(
            popup_chunks[0].x + app.popup_input.cursor_position as u16,
            popup_chunks[0].y,
        ));

        if let Some(ref err) = app.popup_error_msg {
            let err_widget =
                Paragraph::new(err.as_str()).style(Style::default().fg(Color::Red));
            f.render_widget(err_widget, popup_chunks[2]);
        }
    }
}

fn render_help(f: &mut Frame) {
    let area = centered_rect(72, 28, f.area());
    f.render_widget(Clear, area);

    let sec = Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD);
    let key = Style::default().fg(Color::Yellow);
    let dim = Style::default().fg(Color::DarkGray);

    macro_rules! row {
        ($k:expr, $d:expr) => {
            Line::from(vec![
                Span::styled(format!("  {:<12}", $k), key),
                Span::raw($d),
            ])
        };
    }
    macro_rules! sep {
        ($t:expr) => {
            Line::from(Span::styled(
                format!("── {} {}", $t, "─".repeat(34usize.saturating_sub($t.len() + 4))),
                sec,
            ))
        };
    }

    let lines: Vec<Line> = vec![
        sep!("Normal"),
        row!("r",       "Grabar audio"),
        row!("m",       "Toggle auto / manual validación"),
        row!("a",       "Añadir PDF al RAG"),
        row!("g",       "Añadir Gemini API Key"),
        row!("p",       "Ver API keys (8 chars)"),
        row!("j / k",   "Navegar lista activa / scroll Log"),
        row!("Espacio", "Seleccionar fuente RAG o archivo"),
        row!("Tab",     "Cambiar panel (RAG → Archivos → Log)"),
        row!("h",       "Esta pantalla de ayuda"),
        row!("q",       "Salir"),
        Line::from(Span::styled("", dim)),
        sep!("Record"),
        row!("Enter",   "Detener grabación y transcribir"),
        row!("p",       "Pausar / reanudar grabación"),
        row!("Esc",     "Cancelar grabación (descarta el audio)"),
        Line::from(Span::styled("", dim)),
        sep!("Review"),
        row!("Enter",   "Aceptar y enviar a IA"),
        row!("i",       "Editar transcripción"),
        row!("Esc",     "Descartar transcripción"),
        Line::from(Span::styled("", dim)),
        sep!("Insert"),
        row!("Esc",     "Confirmar edición → volver a Review"),
        row!("← / →",  "Mover cursor"),
        Line::from(Span::styled("", dim)),
        sep!("Popups (PDF y API Key)"),
        row!("Enter",   "Confirmar"),
        row!("Esc",     "Cancelar"),
    ];

    let help = Paragraph::new(Text::from(lines))
        .block(
            Block::default()
                .title(" Atajos de teclado ")
                .borders(Borders::ALL)
                .border_style(Style::default().fg(Color::Cyan)),
        );

    f.render_widget(help, area);
}

fn centered_rect(percent_x: u16, height: u16, area: Rect) -> Rect {
    let vert_margin = area.height.saturating_sub(height) / 2;
    let popup_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(vert_margin),
            Constraint::Length(height),
            Constraint::Min(0),
        ])
        .split(area);

    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(popup_layout[1])[1]
}
