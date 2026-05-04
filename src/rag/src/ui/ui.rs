use crate::ui::app::{App, InputMode};
use ratatui::{
    prelude::*,
    widgets::{Block, Borders, Clear, Gauge, List, ListItem, Paragraph, Wrap},
};

fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let popup_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(r);

    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(popup_layout[1])[1]
}

pub fn ui(f: &mut Frame, app: &mut App) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // Header
            Constraint::Min(0),    // Main
            Constraint::Length(3), // Footer
        ])
        .split(f.area());

    let main_layout = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(30), Constraint::Percentage(70)])
        .split(chunks[1]);
    // --- DIVISIÓN DE LA BARRA LATERAL (Izquierda) ---
    let sidebar_chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(0),    // Lista de libros (ocupa lo que sobra)
            Constraint::Length(3), // Indicador de Modo
        ])
        .split(main_layout[0]);

    // --- PANEL DERECHO (Chat + Input) ---
    let right_chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(0),    // Chat history
            Constraint::Length(3), // Input box
        ])
        .split(main_layout[1]);

    // 1. Unimos los mensajes en un gran string de Markdown
    // Usamos doble salto de línea para que el parser de Markdown respete los párrafos
    let mut combined_markdown = app.messages.join("\n\n");

    if app.is_processing {
        let elapsed = app.start_time.map(|t| t.elapsed().as_secs()).unwrap_or(0);
        let progress_str = format!(
            "\n\n> ⏳ **Procesando PDF:** {}% | {}s | {}",
            app.progress_percent, elapsed, app.progress_msg
        );
        combined_markdown.push_str(&progress_str);
    }

    // 2. Convertimos el Markdown a ratatui::text::Text
    // Esto ya aplica colores a los bloques de código y estilos a negritas/listas
    let markdown_text = tui_markdown::from_str(&combined_markdown);

    // 3. Renderizamos el widget Paragraph usando el texto procesado
    let chat_widget = Paragraph::new(markdown_text)
        .block(
            Block::default()
                .title(" Chat / Respuesta ")
                .borders(Borders::ALL),
        )
        // Importante: con código Markdown, a veces es mejor trim: false
        // para mantener la indentación del código.
        .wrap(Wrap { trim: false })
        .scroll((app.scroll, 0));

    f.render_widget(chat_widget, right_chunks[0]);

    // 2. Renderizar Input
    let input_widget = Paragraph::new(app.chat_input.content.as_str())
        .style(Style::default().fg(Color::Yellow))
        .block(
            Block::default()
                .title(" Pregunta algo ")
                .borders(Borders::ALL),
        );

    f.render_widget(input_widget, right_chunks[1]);

    if let InputMode::Insert = app.mode {
        f.set_cursor_position(Position::new(
            // x: inicio del recuadro + posición del cursor + 1 (por el borde)
            right_chunks[1].x + app.chat_input.cursor_position as u16 + 1,
            // y: línea del recuadro del input
            right_chunks[1].y + 1,
        ));
    }
    // Sidebar y Lista de Libros
    let items: Vec<ListItem> = app
        .libros
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let prefix = if app.selected_sources.contains(&i) {
                "[X] "
            } else {
                "[  ] "
            };
            ListItem::new(format!("{}{}", prefix, l))
        })
        .collect();

    let list_widget = List::new(items)
        .block(
            Block::default()
                .title(" Fuentes (Espacio para elegir) ")
                .borders(Borders::ALL),
        )
        .highlight_style(Style::default().bg(Color::Red));

    f.render_stateful_widget(list_widget, sidebar_chunks[0], &mut app.libros_state);
    // --- 2. INDICADOR DE MODO (en el chunk inferior) ---
    let (mode_str, mode_color) = match app.mode {
        InputMode::Normal => (" NORMAL ", Color::Blue),
        InputMode::Insert => (" INSERT ", Color::Cyan),
        InputMode::AddBookPopup => (" POPUP  ", Color::Magenta),
    };

    let mode_widget = Paragraph::new(Span::styled(
        mode_str,
        Style::default()
            .fg(Color::Black)
            .bg(mode_color)
            .add_modifier(Modifier::BOLD),
    ))
    .alignment(Alignment::Center)
    .block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(mode_color)),
    );

    f.render_widget(mode_widget, sidebar_chunks[1]);
    if let InputMode::AddBookPopup = app.mode {
        let area = centered_rect(50, 10, f.area());
        f.render_widget(Clear, area); // limpia el fondo

        let block = Block::default()
            .title(" Añadir Archivo (Ruta) ")
            .borders(Borders::ALL);
        let inner_area = block.inner(area);
        f.render_widget(block, area);

        let popup_chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(1), // input
                Constraint::Min(0),    // padding
                Constraint::Length(1), // err msg
            ])
            .split(inner_area);

        let input_widget = Paragraph::new(app.popup_input.content.as_str())
            .style(Style::default().fg(Color::Yellow));

        f.render_widget(input_widget, popup_chunks[0]);

        f.set_cursor_position(Position::new(
            // x: inicio del input + posición del cursor
            popup_chunks[0].x + app.popup_input.cursor_position as u16,
            // y: línea del input
            popup_chunks[0].y,
        ));

        if let Some(ref err) = app.popup_error_msg {
            let err_widget = Paragraph::new(err.as_str()).style(Style::default().fg(Color::Red));
            f.render_widget(err_widget, popup_chunks[2]);
        }
    }

    if app.is_processing {
        // Calculamos los segundos transcurridos
        let elapsed = app.start_time.map(|t| t.elapsed().as_secs()).unwrap_or(0);

        // Creamos una etiqueta pro: [ 45% | 12s | Vectorizando IA... ]
        let label = format!(
            " {}% | {}s | {} ",
            app.progress_percent, elapsed, app.progress_msg
        );

        let gauge = Gauge::default()
            .block(
                Block::default()
                    .title(" Procesando PDF ")
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(Color::Green)),
            )
            .gauge_style(Style::default().fg(Color::Green).bg(Color::DarkGray))
            .percent(app.progress_percent)
            .label(label); // <-- Usamos nuestra nueva etiqueta formateada

        f.render_widget(gauge, chunks[2]);
    }
}
