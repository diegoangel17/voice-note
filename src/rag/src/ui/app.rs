use crate::engine::embedder::Embedder;
use crate::engine::search::query_tables;
use crate::{ui::components::TextInput, utils::settings::*};
use ratatui::widgets::ListState;
use std::collections::HashSet;
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

pub enum ProgressUpdate {
    Iniciando(String),
    ExtrayendoTexto { actual: usize, total: usize },
    Vectorizando { actual: usize, total: usize },
    GuardandoBD,
    Completado(String),
    Error(String),
    LlmChunk(String),
    MostrarContexto(String),
}

#[derive(PartialEq)]
pub enum InputMode {
    Normal,
    Insert,
    AddBookPopup,
}

pub struct App {
    pub settings: Settings,
    pub chat_input: TextInput,
    pub messages: Vec<String>,
    pub scroll: u16,
    pub mode: InputMode,

    pub libros: Vec<String>,
    pub libros_state: ListState,
    pub selected_sources: HashSet<usize>,

    pub popup_input: TextInput,
    pub popup_error_msg: Option<String>,

    pub action_tx: UnboundedSender<ProgressUpdate>,
    pub action_rx: UnboundedReceiver<ProgressUpdate>,

    pub is_processing: bool,
    pub progress_msg: String,
    pub progress_percent: u16,
    pub start_time: Option<Instant>,
    pub current_phase: String,

    pub embedder: Arc<Embedder>,
}

impl App {
    pub async fn new() -> Self {
        let settings = load_settings().unwrap_or_default();
        let libros = Self::cargar_registro_libros(&settings.db_path).await;

        let mut libros_state = ListState::default();
        if !libros.is_empty() {
            libros_state.select(Some(0));
        }

        let embedder = Arc::new(
            Embedder::new(&settings.model_path).expect("Falló al cargar el modelo de embeddings"),
        );

        let (tx, rx) = unbounded_channel();

        Self {
            settings,
            chat_input: TextInput::new(),
            messages: Vec::new(),
            scroll: 0,
            mode: InputMode::Normal,
            libros,
            libros_state,
            selected_sources: HashSet::new(),
            popup_input: TextInput::new(),
            popup_error_msg: None,
            action_tx: tx,
            action_rx: rx,
            is_processing: false,
            progress_msg: String::new(),
            progress_percent: 0,
            start_time: None,
            current_phase: String::new(),
            embedder: embedder,
        }
    }

    async fn cargar_registro_libros(db_path: &str) -> Vec<String> {
        if let Ok(db) = lancedb::connect(db_path).execute().await {
            if let Ok(names) = db.table_names().execute().await {
                return names;
            }
        }
        Vec::new()
    }

    pub fn send_message(&mut self) {
        if !self.chat_input.content.is_empty() {
            let tx = self.action_tx.clone();
            self.messages
                .push(format!("**Tú**:\n{}", self.chat_input.content));
            self.messages
                .push("> **Bibliotecai**:\n> *Pensando...*".into());

            let query_text = self.chat_input.content.clone();
            self.chat_input.clear();
            self.chat_input.cursor_position = 0;

            let mut tablas = Vec::new();
            if self.selected_sources.is_empty() {
                tablas = self.libros.clone();
            } else {
                for &i in &self.selected_sources {
                    if let Some(libro) = self.libros.get(i) {
                        tablas.push(libro.clone());
                    }
                }
            }

            let settings = self.settings.clone();
            let worker_embedder = self.embedder.clone();

            tokio::spawn(async move {
                match query_tables(&query_text, &tablas, &settings, worker_embedder).await {
                    Ok(contexto) => {
                        let ollama = crate::engine::modellm::OllamaClient::new(
                            settings.url,
                            settings.modelo,
                        );

                        let fragmentos_str: Vec<String> = contexto
                            .iter()
                            .map(|c| format!("Doc: {} | Pág: {}\n{}", c.source, c.page, c.text))
                            .collect();

                        let contexto_formateado = format!(
                            "📚 **Fragmentos Recuperados:**\n\n{}",
                            fragmentos_str.join("\n\n")
                        );

                        let _ = tx.send(ProgressUpdate::MostrarContexto(contexto_formateado));

                        if let Err(e) = ollama
                            .preguntar_streaming(&query_text, &contexto, tx.clone())
                            .await
                        {
                            let _ = tx.send(ProgressUpdate::Error(e.to_string()));
                        }
                    }
                    Err(e) => {
                        let _ = tx.send(ProgressUpdate::Error(e.to_string()));
                    }
                }
            });
        }
    }

    pub fn scroll_down(&mut self) {
        self.scroll = self.scroll.saturating_add(1);
    }

    pub fn scroll_up(&mut self) {
        self.scroll = self.scroll.saturating_sub(1);
    }

    // --- Lógica de Selección de Fuentes ---

    pub fn next_libro(&mut self) {
        if self.libros.is_empty() {
            return;
        }
        let i = match self.libros_state.selected() {
            Some(i) => {
                if i >= self.libros.len() - 1 {
                    0
                } else {
                    i + 1
                }
            }
            None => 0,
        };
        self.libros_state.select(Some(i));
    }

    pub fn previous_libro(&mut self) {
        if self.libros.is_empty() {
            return;
        }
        let i = match self.libros_state.selected() {
            Some(i) => {
                if i == 0 {
                    self.libros.len() - 1
                } else {
                    i - 1
                }
            }
            None => 0,
        };
        self.libros_state.select(Some(i));
    }

    pub fn toggle_source(&mut self) {
        if let Some(i) = self.libros_state.selected() {
            if self.selected_sources.contains(&i) {
                self.selected_sources.remove(&i);
            } else {
                self.selected_sources.insert(i);
            }
        }
    }

    pub fn confirm_popup(&mut self) {
        let trimmed = self.popup_input.content.trim().to_string();
        let expanded = shellexpand::full(&trimmed)
            .unwrap_or(std::borrow::Cow::Borrowed(&trimmed))
            .to_string();

        let path = std::path::Path::new(&expanded);

        // is_file() es más seguro que exists()
        if path.is_file() {
            let tx = self.action_tx.clone();
            let path_str = expanded.clone();

            // 1. Avisamos al usuario que empezamos
            self.messages.push(format!(
                "⏳ **Sistema**: Vectorizando `{}`... (esto tomará unos momentos)",
                path_str
            ));

            let worker_settings = self.settings.clone();
            let worker_embedder = self.embedder.clone();

            // 2. Lanzamos el proceso a otro hilo. ¡No usamos await en la UI!
            tokio::spawn(async move {
                if let Err(e) = crate::engine::ingest::procesar_nuevo_pdf(
                    path_str,
                    worker_settings,
                    tx.clone(),
                    worker_embedder,
                )
                .await
                {
                    let _ = tx.send(ProgressUpdate::Error(e.to_string()));
                }
            });

            self.is_processing = true;

            // 3. Limpiamos el popup y volvemos al modo normal al instante
            self.popup_input.clear();
            self.popup_input.cursor_position = 0;
            self.popup_error_msg = None;
            self.mode = InputMode::Normal;
        } else {
            self.popup_error_msg = Some("Ruta no válida o el archivo no existe.".to_string());
        }
    }
}
