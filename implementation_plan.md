# Voice-Note TUI — Plan de Implementación (FINAL v3)

TUI (ratatui) que graba audio → transcribe con whisper-cli → (opcionalmente) enriquece con RAG → envía a Google AI (Gemma) → genera/actualiza archivos `.md` o `.excalidraw`.

---

## Decisiones de Diseño (Confirmadas)

| Tema | Decisión |
|------|----------|
| Interfaz | TUI ratatui (reutiliza base de BibliotecAI) |
| Layout | Panel izq dividido: arriba fuentes RAG, abajo archivos de trabajo |
| Archivos de trabajo | Escaneo del directorio actual (`*.md`, `*.excalidraw`) |
| Grabación | `r` inicia → `Enter` detiene → transcripción automática |
| Timer | Sí, visible durante grabación |
| Validación | Toggle `m` en Normal (auto/manual). Auto: envía directo. Manual: muestra para editar |
| RAG | Reutiliza DB de BibliotecAI, ruta en `settings.toml`, selección en panel izq |
| Modelo AI | Gemma más grande, rotación de keys, fallback |
| System instruction | Única. Ambos formatos. IA decide tipo por contenido del audio |
| Respuesta IA | JSON: `{ tipo, nombre, contenido }` |
| Actualizar archivo | Se envía archivo completo a IA, devuelve versión completa actualizada |
| Conflicto formato | Prompt fuerza adaptar al formato del archivo seleccionado |
| Nombre archivo nuevo | IA sugiere nombre basado en tema central |
| Ubicación salida | Directorio actual |
| Historial | Muestra transcripciones + logs en panel derecho |

---

## Estructura Final

```
voice-note/
├── Cargo.toml                  ← UNIFICADO
├── .env                        ← Keys Gemini (movido de google_ai/)
├── settings.toml               ← Config unificada (movido+extendido de rag/)
├── src/
│   ├── main.rs                 ← Setup terminal + bucle TUI
│   ├── asr/
│   │   ├── mod.rs              ← pub mod audio; pub mod transcriber;
│   │   ├── audio.rs            ← Grabación sox (adaptado para señal externa de stop)
│   │   └── transcriber.rs      ← whisper-cli (sin cambios)
│   ├── google_ai/
│   │   ├── mod.rs              ← pub mod models; pub mod solicitud; pub mod types;
│   │   ├── types.rs            ← ModelosDisponibles + AiResponse
│   │   ├── models.rs           ← Listar/filtrar modelos (ajustar imports)
│   │   └── solicitud.rs        ← Enviar prompt, parsear JSON (adaptar system instruction)
│   ├── rag/
│   │   ├── mod.rs              ← pub mod db; pub mod embedder; pub mod search; pub mod chunks;
│   │   ├── db.rs               ← LanceDB (de rag/src/db/mod.rs, ajustar imports)
│   │   ├── embedder.rs         ← BERT embeddings (de rag/src/engine/, ajustar imports)
│   │   ├── search.rs           ← Búsqueda vectorial (de rag/src/engine/, ajustar imports)
│   │   └── chunks.rs           ← ChunkData (de rag/src/utils/, sin cambios)
│   ├── ui/
│   │   ├── mod.rs
│   │   ├── app.rs              ← Estado central (modos, listas, canales async)
│   │   ├── ui.rs               ← Render layout (panel izq split + panel der chat/log)
│   │   ├── events.rs           ← Teclas por modo (Normal/Record/Review/Insert/etc)
│   │   └── components.rs       ← TextInput (de rag/src/ui/, sin cambios)
│   ├── orchestrator.rs         ← Pipeline async (record→transcribe→rag→AI→write)
│   ├── prompts.rs              ← System instruction + template prompt
│   ├── output.rs               ← Crear/actualizar archivos
│   └── config.rs               ← Settings unificado + load_api_keys
```

### Se eliminan (no migran)
- `rag/src/engine/modellm.rs` (Ollama → reemplazado por Google AI)
- `rag/src/engine/ingest.rs` (ingesta PDF, no aplica)
- `rag/src/utils/estados_rag.rs` (se reescribe)
- `rag/src/utils/sanitize_table.rs` (solo ingesta)
- `google_ai/src/orquestador.rs` (reemplazado por orchestrator.rs)
- Todos los `main.rs`, `Cargo.toml`, `Cargo.lock`, `.git/`, `.idea/` internos

---

## Cambios por Archivo

### PASO 1: `Cargo.toml` (raíz) — REESCRIBIR

```toml
[package]
name = "voice-note"
version = "0.1.0"
edition = "2024"

[dependencies]
anyhow = "1"
tokio = { version = "1", features = ["full"] }
serde = { version = "1.0", features = ["derive"] }
serde_json = "1.0"
crossterm = "0.29.0"
ratatui = "0.30.0"
reqwest = { version = "0.11", features = ["json"] }
regex = "1"
dotenvy = "0.15"
candle-core = { version = "0.10.2", features = ["mkl"] }
candle-nn = { version = "0.10.2", features = ["mkl"] }
candle-transformers = "0.10.2"
tokenizers = "0.21.0"
lancedb = "0.27.2"
arrow-array = "57.3.0"
arrow-schema = "57.3.0"
futures = "0.3"
futures-util = "0.3"
config = "0.15.22"
shellexpand = "3.1.0"
chrono = "0.4"

[profile.release]
lto = "thin"
codegen-units = 1
```

---

### PASO 2: `settings.toml` (raíz) — CREAR extendido

```toml
# ASR
model_path_whisper = "~/Modelos/ggml-large-v3-turbo.bin"
language = "es"
max_recording_secs = 600

# RAG
embedding_model_path = "./src/model"
db_path = "data/lancedb"
max_concurrent_tasks = 4
batch_size = 32
limit_per_table = 5
limit_context_final = 10
```

---

### PASO 3: `src/config.rs` — NUEVO

```rust
use anyhow::Result;
use config::Config;
use serde::Deserialize;

#[derive(Deserialize, Clone)]
pub struct Settings {
    // ASR
    pub model_path_whisper: String,
    pub language: String,
    pub max_recording_secs: u64,
    // RAG
    pub embedding_model_path: String,
    pub db_path: String,
    pub limit_per_table: usize,
    pub limit_context_final: usize,
    pub max_concurrent_tasks: usize,
    pub batch_size: usize,
}

// impl Default con valores sensatos

pub fn load_settings() -> Result<Settings> {
    // Config::builder + File("settings") + try_deserialize
}

pub fn load_api_keys() -> Result<Vec<String>> {
    dotenvy::dotenv().ok();
    // Iterar GEMINI_KEY_1, GEMINI_KEY_2, ...
    // panic si vacío
}
```

---

### PASO 4: `src/asr/` — REESTRUCTURAR

- **`mod.rs`**: `pub mod audio; pub mod transcriber;`
- **`audio.rs`**: Mover de `asr/src/audio.rs`. Adaptar `record()` para aceptar un `Arc<AtomicBool>` externo como señal de stop (la TUI controla cuándo parar, no stdin).
- **`transcriber.rs`**: Mover sin cambios de `asr/src/transcriber.rs`.

**Cambio clave en `audio.rs`:**
```rust
// Antes: thread interno lee stdin para parar
// Después: recibe stop_signal desde la TUI
pub fn record(output_path: &Path, max_duration: Duration, stop_signal: Arc<AtomicBool>) -> Result<()> {
    // ... spawn sox igual
    // En vez de leer stdin, poll stop_signal.load() cada 100ms
    // Cuando true → enviar SIGINT a sox
}
```

---

### PASO 5: `src/google_ai/` — REESTRUCTURAR

- **`mod.rs`**: `pub mod models; pub mod solicitud; pub mod types;`
- **`types.rs`**: Renombrar `app_state.rs` + agregar:
```rust
#[derive(Deserialize)]
pub struct AiResponse {
    pub tipo: String,       // "md" o "excalidraw"
    pub nombre: String,     // nombre sugerido
    pub contenido: String,  // contenido del archivo
}
```
- **`models.rs`**: Mover, ajustar `use crate::google_ai::types::*;`
- **`solicitud.rs`**: Mover, cambiar system instruction para que sea parámetro. Parsear respuesta como `AiResponse`.

**Cambio en `solicitud.rs`:**
```rust
pub async fn solicitud(
    key: &str,
    lista_modelos: &[String],
    prompt: &str,
    system_instruction: &str,  // NUEVO: dinámico
) -> Result<String, Value> {
    let body = json!({
        "systemInstruction": { "parts": [{ "text": system_instruction }] },
        "contents": [{ "parts": [{ "text": prompt }] }],
        "generationConfig": { "temperature": 1 }
    });
    // ... resto igual, itera modelos con fallback
}
```

---

### PASO 6: `src/rag/` — REESTRUCTURAR

- **`mod.rs`**: `pub mod db; pub mod embedder; pub mod search; pub mod chunks;`
- **`db.rs`**: Mover de `rag/src/db/mod.rs`. Ajustar: `use crate::rag::chunks::ChunkData;`
- **`embedder.rs`**: Mover de `rag/src/engine/embedder.rs`. Sin cambios internos.
- **`search.rs`**: Mover de `rag/src/engine/search.rs`. Ajustar imports a usar `crate::rag::*` y `crate::config::Settings`.
- **`chunks.rs`**: Mover de `rag/src/utils/chunks.rs`. Sin cambios.

---

### PASO 7: `src/ui/app.rs` — NUEVO (basado en BibliotecAI)

```rust
pub enum InputMode {
    Normal,        // Navegación (j/k, Space, r, m, q)
    Record,        // Grabando (Enter para parar, Esc cancela)
    Transcribing,  // Automático, sin input
    Review,        // Mostrar transcripción (Enter acepta, i edita, Esc descarta)
    Insert,        // Editar texto (Esc vuelve a Review)
    Processing,    // Esperando Google AI, sin input
}

pub enum AppAction {
    RecordingStopped,
    TranscriptionReady(String),
    AiResponseReady(AiResponse),
    AiError(String),
}

pub struct App {
    pub settings: Settings,
    pub mode: InputMode,
    pub chat_input: TextInput,
    pub messages: Vec<String>,
    pub scroll: u16,
    pub auto_validate: bool,

    // Panel izq superior: fuentes RAG
    pub libros: Vec<String>,
    pub libros_state: ListState,
    pub selected_sources: HashSet<usize>,

    // Panel izq inferior: archivos de trabajo
    pub archivos: Vec<String>,
    pub archivos_state: ListState,
    pub selected_file: Option<usize>,

    // Canales async
    pub action_tx: UnboundedSender<AppAction>,
    pub action_rx: UnboundedReceiver<AppAction>,

    // RAG
    pub embedder: Arc<Embedder>,

    // Grabación
    pub recording_start: Option<Instant>,
    pub stop_signal: Arc<AtomicBool>,
    pub current_transcription: Option<String>,
}
```

**`App::new()`**: Carga settings, conecta LanceDB para listar tablas, escanea directorio actual para archivos, carga embedder.

**`App::scan_files()`**: `glob("*.md")` + `glob("*.excalidraw")` del directorio actual.

---

### PASO 8: `src/ui/ui.rs` — NUEVO (basado en BibliotecAI)

Layout:
```
┌──────────────┬──────────────────────────────┐
│ RAG Sources  │                              │
│ [x] libro1   │  Chat / Log                  │
│ [ ] libro2   │  [transcripción]             │
│              │  [respuesta IA]              │
├──────────────│  ...                         │
│ Archivos     │                              │
│ > nota.md    │                              │
│   diag.excal │                              │
├──────────────┼──────────────────────────────┤
│ Mode: Normal │ Input: [________________]    │
│ Auto ✓       │                              │
└──────────────┴──────────────────────────────┘

En modo Record:
┌──────────────┬──────────────────────────────┐
│              │  🔴 GRABANDO  00:15          │
│              │  Presiona ENTER para detener │
└──────────────┴──────────────────────────────┘
```

---

### PASO 9: `src/ui/events.rs` — NUEVO

```rust
fn handle_key_events(key, app, should_quit) {
    match app.mode {
        Normal => match key.code {
            Char('q') => *should_quit = true,
            Char('r') => orchestrator::start_recording(app),
            Char('j') => navegar_abajo(app),  // Navegar lista activa
            Char('k') => navegar_arriba(app),
            Char(' ') => toggle_seleccion(app),
            Char('m') => app.auto_validate = !app.auto_validate,
            Tab => cambiar_panel_activo(app),  // Alternar entre RAG y Archivos
            _ => {}
        },
        Record => match key.code {
            Enter => orchestrator::stop_recording(app),
            Esc => orchestrator::cancel_recording(app),
            _ => {}
        },
        Review => match key.code {
            Enter => orchestrator::accept_and_send(app),
            Char('i') => { app.mode = Insert; /* cargar transcripción en input */ }
            Esc => { app.mode = Normal; app.current_transcription = None; }
            _ => {}
        },
        Insert => /* teclas de edición de TextInput, Esc → Review */,
        Transcribing | Processing => { /* bloquear input, solo Esc para cancelar? */ }
    }
}
```

---

### PASO 10: `src/ui/components.rs` — MOVER sin cambios
Copiar de `rag/src/ui/components.rs`.

---

### PASO 11: `src/prompts.rs` — NUEVO

```rust
pub fn system_instruction() -> String {
    r#"Eres un asistente que convierte apuntes de voz en documentos estructurados.
    
    SIEMPRE responde en JSON válido con este schema exacto:
    { "tipo": "md" | "excalidraw", "nombre": "<nombre-descriptivo>", "contenido": "<contenido>" }
    
    - Si el usuario pide un documento markdown, tipo = "md"
    - Si el usuario pide un diagrama/esquema, tipo = "excalidraw" y contenido es JSON de Excalidraw válido
    - El nombre debe ser descriptivo del tema central, sin extensión, snake_case
    - Si se proporciona un archivo existente, DEBES respetar su formato (ignorar si el audio pide otro)
      y devolver el archivo COMPLETO actualizado con la nueva información
    
    [Ejemplos de formato md y excalidraw aquí]
    "#.to_string()
}

pub fn build_prompt(
    transcription: &str,
    rag_context: Option<&str>,
    existing_file: Option<(&str, &str)>,  // (nombre, contenido)
) -> String {
    let mut prompt = format!("Apunte de voz:\n{}\n", transcription);
    if let Some(ctx) = rag_context {
        prompt += &format!("\nContexto de referencia:\n{}\n", ctx);
    }
    if let Some((name, content)) = existing_file {
        prompt += &format!(
            "\nArchivo existente ({}): actualiza este archivo con la nueva información. \
             Respeta el formato del archivo. Devuelve el archivo COMPLETO actualizado.\n{}\n",
            name, content
        );
    }
    prompt
}
```

---

### PASO 12: `src/output.rs` — NUEVO

```rust
pub fn write_output(response: &AiResponse, selected_file: Option<&str>) -> Result<String> {
    if let Some(existing) = selected_file {
        std::fs::write(existing, &response.contenido)?;
        Ok(existing.to_string())
    } else {
        let ext = if response.tipo == "excalidraw" { "excalidraw" } else { "md" };
        let filename = format!("{}.{}", response.nombre, ext);
        std::fs::write(&filename, &response.contenido)?;
        Ok(filename)
    }
}
```

---

### PASO 13: `src/orchestrator.rs` — NUEVO

```rust
pub fn start_recording(app: &mut App) {
    app.mode = InputMode::Record;
    app.stop_signal.store(false, Ordering::SeqCst);
    app.recording_start = Some(Instant::now());
    let tx = app.action_tx.clone();
    let stop = app.stop_signal.clone();
    let settings = app.settings.clone();
    tokio::task::spawn_blocking(move || {
        let path = PathBuf::from("captura.wav");
        let dur = Duration::from_secs(settings.max_recording_secs);
        asr::audio::record(&path, dur, stop).ok();
        let _ = tx.send(AppAction::RecordingStopped);
    });
}

pub fn stop_recording(app: &mut App) {
    app.stop_signal.store(true, Ordering::SeqCst);
    // RecordingStopped llegará por el canal → transición a Transcribing
}

pub fn cancel_recording(app: &mut App) {
    app.stop_signal.store(true, Ordering::SeqCst);
    app.mode = InputMode::Normal;
}

// Llamado cuando llega AppAction::RecordingStopped
pub fn start_transcription(app: &mut App) {
    app.mode = InputMode::Transcribing;
    let tx = app.action_tx.clone();
    let model = expand_home(&app.settings.model_path_whisper);
    let lang = app.settings.language.clone();
    tokio::task::spawn_blocking(move || {
        match asr::transcriber::transcribe(&PathBuf::from("captura.wav"), &model, &lang) {
            Ok(text) => { let _ = tx.send(AppAction::TranscriptionReady(text)); }
            Err(e) => { let _ = tx.send(AppAction::AiError(e.to_string())); }
        }
    });
}

// Llamado cuando llega AppAction::TranscriptionReady
pub fn handle_transcription(app: &mut App, text: String) {
    app.messages.push(format!("🎤 Transcripción:\n{}", &text));
    app.current_transcription = Some(text);
    if app.auto_validate {
        accept_and_send(app);  // Directo a AI
    } else {
        app.mode = InputMode::Review;  // Mostrar para editar
    }
}

pub fn accept_and_send(app: &mut App) {
    app.mode = InputMode::Processing;
    let transcription = app.current_transcription.take().unwrap_or_default();
    let tx = app.action_tx.clone();

    // RAG context
    let selected_tables: Vec<String> = /* tablas seleccionadas */;
    let settings = app.settings.clone();
    let embedder = app.embedder.clone();

    // Archivo existente
    let existing_file: Option<(String, String)> = app.selected_file.map(|i| {
        let name = app.archivos[i].clone();
        let content = std::fs::read_to_string(&name).unwrap_or_default();
        (name, content)
    });

    // API keys
    let api_keys = config::load_api_keys().unwrap_or_default();

    tokio::spawn(async move {
        // 1. RAG (si hay tablas seleccionadas)
        let rag_ctx = if !selected_tables.is_empty() {
            let chunks = rag::search::query_tables(&transcription, &selected_tables, &settings, embedder).await.ok();
            chunks.map(|c| format_chunks(&c))
        } else { None };

        // 2. Construir prompt
        let prompt = prompts::build_prompt(
            &transcription,
            rag_ctx.as_deref(),
            existing_file.as_ref().map(|(n, c)| (n.as_str(), c.as_str())),
        );

        // 3. Obtener modelos Gemma y enviar
        let sys = prompts::system_instruction();
        // Iterar keys → obtener modelos Gemma → solicitud con fallback
        // Parsear respuesta como AiResponse
        // tx.send(AppAction::AiResponseReady(response))
    });
}

// Llamado cuando llega AppAction::AiResponseReady
pub fn handle_ai_response(app: &mut App, response: AiResponse) {
    let selected = app.selected_file.map(|i| app.archivos[i].as_str());
    match output::write_output(&response, selected) {
        Ok(path) => {
            app.messages.push(format!("✅ Archivo guardado: {}", path));
            app.archivos = scan_files();  // Refrescar lista
        }
        Err(e) => app.messages.push(format!("❌ Error: {}", e)),
    }
    app.mode = InputMode::Normal;
}
```

---

### PASO 14: `src/main.rs` — REESCRIBIR

```rust
mod asr; mod google_ai; mod rag;
mod ui; mod orchestrator; mod prompts; mod output; mod config;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    enable_raw_mode()?;
    stdout().execute(EnterAlternateScreen)?;
    stdout().execute(EnableBracketedPaste)?;
    let mut terminal = Terminal::new(CrosstermBackend::new(stdout()))?;
    let mut app = ui::app::App::new().await;
    let mut should_quit = false;

    while !should_quit {
        terminal.draw(|f| ui::ui::ui(f, &mut app))?;
        
        // Drenar canal async
        while let Ok(action) = app.action_rx.try_recv() {
            match action {
                AppAction::RecordingStopped => orchestrator::start_transcription(&mut app),
                AppAction::TranscriptionReady(t) => orchestrator::handle_transcription(&mut app, t),
                AppAction::AiResponseReady(r) => orchestrator::handle_ai_response(&mut app, r),
                AppAction::AiError(e) => { app.messages.push(format!("❌ {}", e)); app.mode = Normal; }
            }
        }

        if event::poll(Duration::from_millis(16))? {
            if let Event::Key(key) = event::read()? {
                if key.kind == KeyEventKind::Press {
                    ui::events::handle_key_events(key, &mut app, &mut should_quit);
                }
            }
        }
    }

    disable_raw_mode()?;
    terminal.backend_mut().execute(LeaveAlternateScreen)?;
    Ok(())
}
```

---

## Orden de Ejecución

| # | Acción | Detalle | Estado |
|---|--------|---------|--------|
| 1 | Limpiar | Eliminar `.git/`, `.idea/`, `Cargo.toml`, `Cargo.lock` de cada sub-proyecto | ✅ Completado |
| 1.5 | Gitignore | Unificar archivos `.gitignore` en uno solo a nivel superior | ✅ Completado |
| 2 | Cargo.toml | Escribir Cargo.toml raíz unificado | ✅ Completado |
| 3 | Config | Mover `.env` a raíz, crear `settings.toml` extendido, crear `src/config.rs` | ✅ Completado |
| 4 | ASR | Crear `src/asr/mod.rs`, mover `audio.rs` (adaptar stop_signal), mover `transcriber.rs` | ✅ Completado |
| 5 | Google AI | Crear `src/google_ai/{mod,types,models,solicitud}.rs`, ajustar imports | ✅ Completado |
| 6 | RAG | Crear `src/rag/{mod,db,embedder,search,chunks}.rs`, ajustar imports | ✅ Completado |
| 7 | UI | Crear `src/ui/{mod,app,ui,events,components}.rs` basado en BibliotecAI | ✅ Completado |
| 8 | Prompts | Crear `src/prompts.rs` | ✅ Completado |
| 9 | Output | Crear `src/output.rs` | ✅ Completado |
| 10 | Orchestrator | Crear `src/orchestrator.rs` | ✅ Completado |
| 11 | Main | Reescribir `src/main.rs` (bucle TUI) | ✅ Completado |
| 12 | Compilar | `cargo check` iterativo hasta 0 errores | ✅ Completado |
| 13 | Probar | Tests unitarios + prueba funcional manual | ⏳ Pendiente |

---

## Dependencia nueva: solo `chrono = "0.4"` (timestamps para logs)

---

## Casos de Prueba

| # | Tipo | Test |
|---|------|------|
| 1 | Unit | `prompts::build_prompt` — con/sin RAG, con/sin archivo existente |
| 2 | Unit | `output::write_output` — crear nuevo, actualizar existente |
| 3 | Unit | `config::load_api_keys` — con/sin env vars |
| 4 | Unit | `config::load_settings` — con/sin settings.toml |
| 5 | Integration | Transcripción con WAV de prueba |
| 6 | Integration | RAG search en DB existente |
| 7 | Integration | Google AI solicitud → JSON parseable |
| 8 | Manual TUI | Record → Transcribe → Review → AI → archivo .md creado |
| 9 | Manual TUI | Seleccionar fuentes RAG → Record → contexto enriquecido |
| 10 | Manual TUI | Seleccionar archivo .md → Record → archivo actualizado |
| 11 | Manual TUI | Conflicto: seleccionar .md + pedir excalidraw → se adapta a .md |
| 12 | Manual TUI | Toggle auto/manual con `m` |

---

## Diagrama de Modos TUI

```mermaid
stateDiagram-v2
    [*] --> Normal
    Normal --> Record: r
    Record --> Normal: Esc (cancelar)
    Record --> Transcribing: Enter (stop sox)
    Transcribing --> Review: TranscriptionReady (manual)
    Transcribing --> Processing: TranscriptionReady (auto)
    Review --> Insert: i (editar)
    Review --> Processing: Enter (aceptar)
    Review --> Normal: Esc (descartar)
    Insert --> Review: Esc
    Processing --> Normal: AiResponseReady / AiError
```
