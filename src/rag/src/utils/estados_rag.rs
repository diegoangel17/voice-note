use crate::ui::app::{App, ProgressUpdate};
use std::time::Instant;

pub fn estados_rag(app: &mut App) {
    while let Ok(update) = app.action_rx.try_recv() {
        // Detectamos si cambió la etapa para congelar el mensaje anterior
        let new_phase = match &update {
            ProgressUpdate::Iniciando(_) => "Iniciando",
            ProgressUpdate::ExtrayendoTexto { .. } => "ExtrayendoTexto",
            ProgressUpdate::Vectorizando { .. } => "Vectorizando",
            ProgressUpdate::GuardandoBD => "GuardandoBD",
            ProgressUpdate::LlmChunk(_) => "Pensando...",
            _ => "",
        };

        if !new_phase.is_empty() && new_phase != app.current_phase {
            if !app.current_phase.is_empty() {
                let elapsed = app.start_time.map(|t| t.elapsed().as_secs()).unwrap_or(0);
                // Empujamos el resultado final de la fase anterior al chat
                app.messages.push(format!(
                    "> ✅ **{}** completado en {}s\n> Último estado: {}",
                    app.current_phase, elapsed, app.progress_msg
                ));
            }
            app.current_phase = new_phase.to_string();
        }

        match update {
            ProgressUpdate::Iniciando(nombre) => {
                app.is_processing = true;
                app.progress_msg = format!("Iniciando: {}", nombre);
                app.progress_percent = 0;
                app.start_time = Some(Instant::now());
            }
            ProgressUpdate::ExtrayendoTexto { actual, total } => {
                app.progress_msg = format!("Extrayendo páginas ({}/{})", actual, total);
                // Calculamos porcentaje y lo mapeamos de 0 a 20% (fase inicial)
                app.progress_percent = ((actual as f32 / total as f32) * 20.0) as u16;
            }
            ProgressUpdate::Vectorizando { actual, total } => {
                app.progress_msg = format!("Vectorizando IA ({}/{})", actual, total);
                // Mapeamos de 20% a 90% (fase pesada)
                app.progress_percent = 20 + ((actual as f32 / total as f32) * 70.0) as u16;
            }
            ProgressUpdate::GuardandoBD => {
                app.progress_msg = "Escribiendo en base de datos...".into();
                app.progress_percent = 95;
            }
            ProgressUpdate::Completado(tabla) => {
                app.is_processing = false;
                let elapsed = app.start_time.map(|t| t.elapsed().as_secs()).unwrap_or(0);
                let final_progress =
                    format!("> ⏳ **Procesando PDF:** 100% | {}s | Completado", elapsed);
                app.start_time = None;
                app.current_phase.clear();
                app.libros.push(tabla.clone());
                app.messages
                    .push(format!("{}\n\n✅ Indexado: {}", final_progress, tabla));
            }
            ProgressUpdate::Error(e) => {
                app.is_processing = false;
                let elapsed = app.start_time.map(|t| t.elapsed().as_secs()).unwrap_or(0);
                let final_progress = format!(
                    "> ⏳ **Procesando PDF:** {}% | {}s | Error",
                    app.progress_percent, elapsed
                );
                app.start_time = None;
                app.current_phase.clear();
                app.messages
                    .push(format!("{}\n\n❌ Error: {}", final_progress, e));
            }
            ProgressUpdate::LlmChunk(chunk) => {
                if let Some(ultimo_mensaje) = app.messages.last_mut() {
                    // Si el último mensaje es el de "Pensando...", lo reemplazamos
                    if ultimo_mensaje.contains("Pensando...") {
                        *ultimo_mensaje = format!("> **BibliotecAI**:\n> {}", chunk);
                    } else {
                        // Si ya estamos escribiendo, simplemente concatenamos el nuevo trozo
                        ultimo_mensaje.push_str(&chunk);
                    }
                }
            }
            ProgressUpdate::MostrarContexto(contexto) => {
                let len = app.messages.len();
                if len > 0 {
                    // Insertamos el contexto justo antes del último mensaje (que es el "Pensando...")
                    app.messages.insert(len - 1, contexto);
                } else {
                    app.messages.push(contexto);
                }

            }
        }
    }
}
