use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::ui::app::{App, AppAction, InputMode};
use crate::google_ai::types::AiResponse;
use crate::config;
use crate::asr;
use crate::rag;
use crate::prompts;
use crate::output;
use crate::google_ai::{models, solicitud};

fn expand_home(path: &str) -> String {
    shellexpand::tilde(path).into_owned()
}

pub fn start_recording(app: &mut App) {
    app.mode = InputMode::Record;
    app.stop_signal.store(false, Ordering::SeqCst);
    app.recording_start = Some(Instant::now());
    let tx = app.action_tx.clone();
    let stop = app.stop_signal.clone();
    let settings = app.settings.clone();
    let recording_path = app.recording_path.clone();
    tokio::task::spawn_blocking(move || {
        let dur = Duration::from_secs(settings.max_recording_secs);
        let _ = asr::audio::record(&recording_path, dur, stop);
        let _ = tx.send(AppAction::RecordingStopped);
    });
}

pub fn stop_recording(app: &mut App) {
    app.stop_signal.store(true, Ordering::SeqCst);
}

pub fn cancel_recording(app: &mut App) {
    app.stop_signal.store(true, Ordering::SeqCst);
    app.mode = InputMode::Normal;
}

pub fn start_transcription(app: &mut App) {
    app.mode = InputMode::Transcribing;
    let tx = app.action_tx.clone();
    let model = expand_home(&app.settings.model_path_whisper);
    let lang = app.settings.language.clone();
    let recording_path = app.recording_path.clone();
    tokio::task::spawn_blocking(move || {
        match asr::transcriber::transcribe(&recording_path, std::path::Path::new(&model), &lang) {
            Ok(text) => { let _ = tx.send(AppAction::TranscriptionReady(text)); }
            Err(e) => { let _ = tx.send(AppAction::AiError(format!("Error de transcripción: {}", e))); }
        }
    });
}

pub fn handle_transcription(app: &mut App, text: String) {
    app.messages.push(format!("🎤 Transcripción:\n{}", text));
    app.current_transcription = Some(text);
    if app.auto_validate {
        accept_and_send(app);
    } else {
        app.mode = InputMode::Review;
        if let Some(t) = &app.current_transcription {
            app.chat_input.content = t.clone();
            app.chat_input.cursor_position = t.chars().count();
        }
    }
}

pub fn accept_and_send(app: &mut App) {
    app.mode = InputMode::Processing;
    let transcription = app.current_transcription.take().unwrap_or_default();
    let tx = app.action_tx.clone();

    // RAG context
    let selected_tables: Vec<String> = app.selected_sources.iter()
        .filter_map(|&i| app.libros.get(i).cloned())
        .collect();
        
    let settings = app.settings.clone();
    let embedder = app.embedder.clone();

    // Archivo existente
    let existing_file: Option<(String, String)> = app.selected_file.and_then(|i| {
        app.archivos.get(i).map(|name| {
            let content = std::fs::read_to_string(name).unwrap_or_default();
            (name.clone(), content)
        })
    });

    // API keys
    let api_keys = match config::load_api_keys() {
        Ok(keys) => keys,
        Err(e) => {
            let _ = tx.send(AppAction::AiError(e.to_string()));
            return;
        }
    };

    tokio::spawn(async move {
        // 1. RAG
        let rag_ctx = if !selected_tables.is_empty() {
            if let Some(emb) = embedder {
                match rag::search::query_tables(&transcription, &selected_tables, &settings, emb).await {
                    Ok(chunks) => {
                        Some(chunks.into_iter().map(|c| c.text).collect::<Vec<_>>().join("\n\n"))
                    }
                    Err(_) => None
                }
            } else {
                None
            }
        } else {
            None
        };

        // 2. Construir prompt
        let prompt = prompts::build_prompt(
            &transcription,
            rag_ctx.as_deref(),
            existing_file.as_ref().map(|(n, c)| (n.as_str(), c.as_str())),
        );

        // 3. System instruction
        let sys = prompts::system_instruction();

        // 4. Enviar a Google AI con fallback (Gemma primero, Gemini después)
        let mut success = false;
        for key in api_keys {
            let disp = models::modelos_disponibles(&key).await;
            if disp.gemma.is_empty() && disp.gemini.is_empty() {
                continue;
            }
            
            let mut list_to_try = disp.gemma;
            list_to_try.extend(disp.gemini);

            match solicitud::solicitud(&key, &list_to_try, &prompt, &sys, &tx).await {
                Ok(ai_resp) => {
                    let _ = tx.send(AppAction::AiResponseReady(ai_resp));
                    success = true;
                    break;
                }
                Err(e) => {
                    let err_str = e.to_string();
                    if err_str.contains("requires_key_rotation") {
                        continue;
                    } else {
                        continue;
                    }
                }
            }
        }
        
        if !success {
            let _ = tx.send(AppAction::AiError("Todos los modelos y keys fallaron".to_string()));
        }
    });
}

pub fn print_keys(app: &mut App) {
    let keys = leer_keys_del_archivo();
    if keys.is_empty() {
        app.messages.push("⚠️ No hay API keys configuradas en ~/.config/voice-note/.env".to_string());
    } else {
        for (i, key) in keys.iter().enumerate() {
            let preview = &key[..key.len().min(8)];
            app.messages.push(format!("🔑 GEMINI_KEY_{}: {}...", i + 1, preview));
        }
    }
}

pub fn confirm_key_popup(app: &mut App) {
    let key = app.popup_input.content.trim().to_string();
    if key.is_empty() {
        app.popup_error_msg = Some("La key no puede estar vacía.".to_string());
        return;
    }

    let env_path = match crate::config::get_app_paths() {
        Ok(p) => p.config_dir.join(".env"),
        Err(e) => {
            app.popup_error_msg = Some(format!("Error al obtener ruta: {}", e));
            return;
        }
    };

    let existing = std::fs::read_to_string(&env_path).unwrap_or_default();
    let next_n = (1_usize..)
        .find(|n| !existing.lines().any(|l| l.starts_with(&format!("GEMINI_KEY_{}=", n))))
        .unwrap_or(1);

    let mut content = existing;
    if !content.is_empty() && !content.ends_with('\n') {
        content.push('\n');
    }
    content.push_str(&format!("GEMINI_KEY_{}={}\n", next_n, key));

    if let Err(e) = std::fs::write(&env_path, &content) {
        app.popup_error_msg = Some(format!("Error al guardar: {}", e));
        return;
    }

    // Disponible de inmediato en el proceso actual
    // SAFETY: single-threaded en este punto del flujo de UI
    unsafe { std::env::set_var(format!("GEMINI_KEY_{}", next_n), &key) };

    app.messages.push(format!("✅ GEMINI_KEY_{} guardada.", next_n));
    app.popup_input.clear();
    app.popup_error_msg = None;
    app.mode = InputMode::Normal;
}

fn leer_keys_del_archivo() -> Vec<String> {
    let Ok(paths) = crate::config::get_app_paths() else { return Vec::new() };
    let env_path = paths.config_dir.join(".env");
    let content = std::fs::read_to_string(&env_path).unwrap_or_default();
    content
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.starts_with("GEMINI_KEY_") || line.starts_with("GEMINI_API_KEY") {
                line.splitn(2, '=').nth(1).map(|v| v.trim().to_string())
            } else {
                None
            }
        })
        .filter(|v| !v.is_empty())
        .collect()
}

pub fn confirm_popup(app: &mut App) {
    let trimmed = app.popup_input.content.trim().to_string();
    let expanded = shellexpand::tilde(&trimmed).into_owned();
    let path = std::path::Path::new(&expanded);

    if path.is_file() {
        let embedder = match &app.embedder {
            Some(e) => Arc::clone(e),
            None => {
                app.popup_error_msg = Some("Embedder no disponible (modelo no cargado).".to_string());
                return;
            }
        };

        let tx = app.action_tx.clone();
        let settings = app.settings.clone();

        app.is_processing = true;
        app.popup_input.clear();
        app.popup_error_msg = None;
        app.mode = InputMode::Normal;

        tokio::spawn(async move {
            if let Err(e) = rag::ingest::procesar_nuevo_pdf(expanded, settings, tx.clone(), embedder).await {
                let _ = tx.send(AppAction::IngestError(e.to_string()));
            }
        });
    } else {
        app.popup_error_msg = Some("Ruta no válida o el archivo no existe.".to_string());
    }
}

pub fn handle_ai_response(app: &mut App, response: AiResponse) {
    let selected = app.selected_file.and_then(|i| app.archivos.get(i).map(|s| s.as_str()));
    match output::write_output(&response, selected) {
        Ok(path) => {
            app.messages.push(format!("✅ Archivo guardado: {}", path));
            app.archivos = App::scan_files();
        }
        Err(e) => app.messages.push(format!("❌ Error al guardar archivo: {}", e)),
    }
    app.mode = InputMode::Normal;
}
