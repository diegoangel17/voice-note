use std::collections::HashSet;
use std::time::Instant;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use ratatui::widgets::ListState;
use tokio::sync::mpsc::{UnboundedSender, UnboundedReceiver};

use crate::config::Settings;
use crate::rag::embedder::Embedder;
use crate::google_ai::types::AiResponse;
use crate::ui::components::TextInput;

#[derive(PartialEq)]
pub enum InputMode {
    Normal,
    Record,
    Transcribing,
    Review,
    Insert,
    Processing,
}

pub enum AppAction {
    RecordingStopped,
    TranscriptionReady(String),
    AiResponseReady(AiResponse),
    AiError(String),
    Log(String),
}

pub struct App {
    pub settings: Settings,
    pub mode: InputMode,
    pub chat_input: TextInput,
    pub messages: Vec<String>,
    pub scroll: u16,
    pub auto_validate: bool,
    pub active_pane: u8, // 0 = RAG, 1 = Archivos

    pub libros: Vec<String>,
    pub libros_state: ListState,
    pub selected_sources: HashSet<usize>,

    pub archivos: Vec<String>,
    pub archivos_state: ListState,
    pub selected_file: Option<usize>,

    pub action_tx: UnboundedSender<AppAction>,
    pub action_rx: UnboundedReceiver<AppAction>,

    pub embedder: Option<Arc<Embedder>>,

    pub recording_start: Option<Instant>,
    pub stop_signal: Arc<AtomicBool>,
    pub current_transcription: Option<String>,
}

impl App {
    pub async fn new() -> anyhow::Result<Self> {
        let settings = crate::config::load_settings().unwrap_or_default();
        
        // Scan for files
        let archivos = Self::scan_files();
        let mut archivos_state = ListState::default();
        if !archivos.is_empty() {
            archivos_state.select(Some(0));
        }

        // List tables from LanceDB
        let mut libros = Vec::new();
        if let Ok(db) = lancedb::connect(&settings.db_path).execute().await {
            if let Ok(names) = db.table_names().execute().await {
                libros = names;
            }
        }
        let mut libros_state = ListState::default();
        if !libros.is_empty() {
            libros_state.select(Some(0));
        }

        // Embedder might fail if model path doesn't exist, handle gracefully
        let embedder = Embedder::new(&settings.embedding_model_path)
            .ok()
            .map(Arc::new);

        let (action_tx, action_rx) = tokio::sync::mpsc::unbounded_channel();

        Ok(Self {
            settings,
            mode: InputMode::Normal,
            chat_input: TextInput::new(),
            messages: Vec::new(),
            scroll: 0,
            auto_validate: true,
            active_pane: 0,

            libros,
            libros_state,
            selected_sources: HashSet::new(),

            archivos,
            archivos_state,
            selected_file: None,

            action_tx,
            action_rx,
            embedder,

            recording_start: None,
            stop_signal: Arc::new(AtomicBool::new(false)),
            current_transcription: None,
        })
    }

    pub fn scan_files() -> Vec<String> {
        let mut files = Vec::new();
        if let Ok(entries) = std::fs::read_dir(".") {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_file() {
                    if let Some(ext) = path.extension() {
                        let ext_str = ext.to_string_lossy();
                        if ext_str == "md" || ext_str == "excalidraw" {
                            if let Some(name) = path.file_name() {
                                files.push(name.to_string_lossy().to_string());
                            }
                        }
                    }
                }
            }
        }
        files.sort();
        files
    }
}
