use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Instant;
use ratatui::widgets::ListState;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use std::sync::atomic::Ordering;

use crate::config::Settings;
use crate::google_ai::types::AiResponse;
use crate::rag::embedder::Embedder;
use crate::ui::components::TextInput;

#[derive(PartialEq)]
pub enum InputMode {
    Normal,
    Record,
    Transcribing,
    Review,
    Insert,
    Processing,
    AddBookPopup,
    AddKeyPopup,
    Help,
}

pub enum AppAction {
    RecordingStopped,
    SegmentPaused,
    TranscriptionReady(String),
    AiResponseReady(AiResponse),
    AiError(String),
    Log(String),
    IngestCompletado(String),
    IngestError(String),
    EmbedderListo(Arc<Embedder>),
    WhisperModelListo(std::path::PathBuf),
}

pub struct App {
    pub settings: Settings,
    pub mode: InputMode,
    pub chat_input: TextInput,
    pub messages: Vec<String>,
    pub scroll: u16,
    pub auto_validate: bool,
    pub active_pane: u8, // 0 = RAG, 1 = Archivos, 2 = Log

    pub libros: Vec<String>,
    pub libros_state: ListState,
    pub selected_sources: HashSet<usize>,

    pub archivos: Vec<String>,
    pub archivos_state: ListState,
    pub selected_file: Option<usize>,

    pub popup_input: TextInput,
    pub popup_error_msg: Option<String>,
    pub is_processing: bool,

    pub action_tx: UnboundedSender<AppAction>,
    pub action_rx: UnboundedReceiver<AppAction>,

    pub embedder: Option<Arc<Embedder>>,
    pub whisper_model_path: Option<PathBuf>,

    pub recording_start: Option<Instant>,
    pub stop_signal: Arc<AtomicBool>,
    pub pause_signal: Arc<AtomicBool>,
    pub is_paused: bool,
    pub current_transcription: Option<String>,
    pub recording_path: PathBuf,
    pub recording_segments: Vec<PathBuf>,
}

impl App {
    pub async fn new() -> anyhow::Result<Self> {
        let settings = crate::config::load_settings().unwrap_or_default();

        let archivos = Self::scan_files();
        let mut archivos_state = ListState::default();
        if !archivos.is_empty() {
            archivos_state.select(Some(0));
        }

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

        let (action_tx, action_rx) = tokio::sync::mpsc::unbounded_channel();

        // Lanzar setup de modelos en background
        let cache_dir = crate::config::get_app_paths()
            .map(|p| p.cache_dir)
            .unwrap_or_else(|_| PathBuf::from(".cache"));
        let settings_clone = settings.clone();
        tokio::spawn(crate::setup::startup(cache_dir, settings_clone, action_tx.clone()));

        let recording_path = std::env::temp_dir().join("voice-note-captura.wav");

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

            popup_input: TextInput::new(),
            popup_error_msg: None,
            is_processing: false,

            action_tx,
            action_rx,
            embedder: None,
            whisper_model_path: None,

            recording_start: None,
            stop_signal: Arc::new(AtomicBool::new(false)),
            pause_signal: Arc::new(AtomicBool::new(false)),
            is_paused: false,
            current_transcription: None,
            recording_path,
            recording_segments: Vec::new(),
        })
    }

    pub fn reset_recording_state(&mut self) {
        self.stop_signal.store(false, Ordering::SeqCst);
        self.pause_signal.store(false, Ordering::SeqCst);
        self.is_paused = false;
        self.recording_start = None;
        self.recording_segments.clear();
    }

    pub fn scan_files() -> Vec<String> {
        let mut files = Vec::new();
        Self::scan_dir(std::path::Path::new("."), std::path::Path::new("."), &mut files);
        files.sort();
        files
    }

    fn scan_dir(base: &std::path::Path, dir: &std::path::Path, files: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                Self::scan_dir(base, &path, files);
            } else if path.is_file() {
                if path.extension().map(|e| e == "md").unwrap_or(false) {
                    if let Ok(rel) = path.strip_prefix(base) {
                        files.push(rel.to_string_lossy().to_string());
                    }
                }
            }
        }
    }
}
