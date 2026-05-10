# voice-note — Documentación del Proyecto

TUI en Rust que graba voz → transcribe con Whisper → (opcionalmente) enriquece con RAG → envía a Google AI (Gemma/Gemini) → genera o actualiza archivos `.md` o `.excalidraw` en el directorio de trabajo. Puede ejecutarse desde cualquier directorio.

---

## Stack Tecnológico

| Componente        | Tecnología                                          |
|-------------------|-----------------------------------------------------|
| Lenguaje          | Rust (edition 2024)                                 |
| TUI               | `ratatui` 0.30 + `crossterm` 0.29                  |
| Grabación         | `sox` (subprocess)                                  |
| Transcripción     | `whisper-cli` (subprocess)                          |
| Embeddings        | `candle` 0.10.2 (BERT local, `paraphrase-multilingual-MiniLM-L12-v2`, feature `mkl`) |
| Descarga modelos  | `reqwest` 0.11 (streaming desde Hugging Face)       |
| Base de datos     | `lancedb` 0.27.2 + `arrow-array`/`arrow-schema` 57.3 |
| Extracción PDF    | `pdf_oxide` 0.3                                     |
| IA generativa     | Google AI API (Gemma primero, Gemini como fallback) — salida: `md` o `mermaid` |
| Async             | `tokio` 1 (full)                                    |
| Rutas del sistema | `directories` 5 (XDG en Linux)                     |
| Configuración     | `config` 0.15 + `settings.toml` + `dotenvy` + `.env` |

---

## Estructura de Módulos

```
src/
├── main.rs              # Bucle TUI: render → drenar canal async → eventos de teclado
├── config.rs            # AppPaths, Settings, load_settings(), load_api_keys(), resolve_model_path()
├── setup.rs             # startup(): checks sox/whisper-cli/keys + descarga modelos en paralelo
├── prompts.rs           # system_instruction() + build_prompt()
├── output.rs            # write_output(), sanitize_excalidraw(), append_raw_log()
├── orchestrator.rs      # Pipeline completo: grabación → transcripción → RAG → IA → archivo
├── asr/
│   ├── mod.rs
│   ├── audio.rs         # record_segment(), concat_segments(), cleanup_segments(), SegmentEnd
│   └── transcriber.rs   # transcribe(): whisper-cli subprocess
├── google_ai/
│   ├── mod.rs
│   ├── types.rs         # ModelosDisponibles + AiResponse
│   ├── models.rs        # modelos_disponibles(), comprobar_api()
│   └── solicitud.rs     # solicitud(): envío con fallback por modelo y key, strip_code_fences()
├── rag/
│   ├── mod.rs
│   ├── chunks.rs        # ChunkData + chunk_text_per_page()
│   ├── db.rs            # Database: schema Arrow, save_table(), search_table()
│   ├── embedder.rs      # Embedder: from_files(), embed() (masked pooling + L2 norm)
│   ├── search.rs        # query_tables(): vectoriza → busca → ordena → top-k
│   ├── ingest.rs        # procesar_nuevo_pdf(): PDF → chunks → embeddings → lancedb
│   └── sanitize.rs      # sanitize_table_name(): normaliza nombre para lancedb
└── ui/
    ├── mod.rs
    ├── app.rs           # App (estado central), InputMode, AppAction
    ├── ui.rs            # Render TUI: layout, paneles, popup, barra de estado, render_help()
    ├── events.rs        # handle_key_events(): teclas por modo
    └── components.rs    # TextInput: editor de texto con cursor UTF-8
```

---

## Rutas del Sistema (XDG)

El binario puede ejecutarse desde cualquier directorio. Las rutas de datos son fijas por sistema operativo:

| Qué | Linux | macOS |
|-----|-------|-------|
| `settings.toml` + `.env` | `~/.config/voice-note/` | `~/Library/Application Support/voice-note/` |
| Base de datos LanceDB | `~/.local/share/voice-note/lancedb/` | `~/Library/Application Support/voice-note/lancedb/` |
| Caché modelos | `~/.cache/voice-note/` | `~/Library/Caches/voice-note/` |
| WAV temporal | `$TMPDIR/voice-note-captura.wav` | ídem |
| Segmentos WAV | `$TMPDIR/voice-note-seg-{N}.wav` | ídem |

`get_app_paths()` en `src/config.rs` crea los directorios si no existen. `db_path` **no aparece en settings.toml** — siempre se resuelve desde `AppPaths::data_dir`.

Los archivos `.md` y `.excalidraw` de salida se generan en el **directorio de trabajo actual** (comportamiento intencional). `scan_files()` busca recursivamente en el directorio actual.

---

## Configuración

### `~/.config/voice-note/settings.toml`

Creado automáticamente con valores por defecto en el primer arranque:

```toml
# ASR
language = "es"
max_recording_secs = 600

# Modelos (dejar vacío para descarga automática en ~/.cache/voice-note/)
# model_path_whisper = ""
# model_path_embedder = ""

# RAG (ajuste avanzado)
max_concurrent_tasks = 4
batch_size = 32
limit_per_table = 5
limit_context_final = 10
```

`model_path_whisper` y `model_path_embedder` están comentados por defecto (vacío = descarga automática al caché). Si el usuario proporciona una ruta, se usa esa ruta sin descarga (soporta `~`). La resolución se hace en `config::resolve_model_path()`.

### `~/.config/voice-note/.env`

```
GEMINI_KEY_1=...
GEMINI_KEY_2=...   # opcional, rotación automática si hay cuota agotada
```

`load_api_keys()` busca primero en `~/.config/voice-note/.env`, luego en el directorio actual como fallback (útil en desarrollo). Falla si no encuentra ninguna key. También acepta la variable `GEMINI_API_KEY` como alternativa a `GEMINI_KEY_1`.

### Modelos

**Embeddings:** `sentence-transformers/paraphrase-multilingual-MiniLM-L12-v2` (~120 MB)
Archivos: `model.safetensors`, `tokenizer.json`, `config.json`. Caché en `~/.cache/voice-note/paraphrase-multilingual-MiniLM-L12-v2/`. Descarga individual por archivo con progreso (10% increments).

**Whisper:** `ggml-large-v3-turbo.bin` (~820 MB)
Descargado desde `huggingface.co/ggerganov/whisper.cpp`. Caché en `~/.cache/voice-note/ggml-large-v3-turbo.bin`. Descarga con archivo `.part` renombrado atómicamente al completar.

Ambos modelos se descargan en paralelo (`tokio::join!`) al iniciar la app. Progreso visible en el Log.

---

## Estado Central (`src/ui/app.rs`)

### `InputMode`
| Modo             | Descripción                                                      |
|------------------|------------------------------------------------------------------|
| `Normal`         | Navegación general                                               |
| `Record`         | Grabando audio con sox (segmentos)                               |
| `Transcribing`   | Whisper procesando el WAV (bloquea input salvo Tab/j/k)          |
| `Review`         | Muestra transcripción antes de enviar (modo manual)              |
| `Insert`         | Editar la transcripción antes de enviar                          |
| `Processing`     | Esperando respuesta de Google AI (bloquea input salvo Tab/j/k)  |
| `AddBookPopup`   | Modal para ingresar ruta de PDF a vectorizar                     |
| `AddKeyPopup`    | Modal para añadir una Gemini API key                             |
| `Help`           | Overlay de ayuda con todos los atajos organizados por modo       |

### `AppAction` (canal async → UI)
| Variante                  | Quién la envía              | Efecto en main loop                                    |
|---------------------------|-----------------------------|--------------------------------------------------------|
| `RecordingStopped`        | `asr::audio` (stop/max)     | Si mode==Record: inicia transcripción                  |
| `SegmentPaused`           | `asr::audio` (pause)        | Llama `on_segment_paused()` (resetea pause_signal)     |
| `TranscriptionReady(t)`   | `asr::transcriber`          | Muestra texto; auto_validate → send directo o Review   |
| `AiResponseReady(r)`      | `google_ai::solicitud`      | Escribe archivo, refresca lista, → Normal              |
| `AiError(e)`              | orchestrator                | Log + → Normal                                         |
| `Log(msg)`                | setup / orchestrator / ingest | Agrega mensaje al Log                                |
| `IngestCompletado(name)`  | `rag::ingest`               | Agrega libro a lista, is_processing = false            |
| `IngestError(e)`          | `rag::ingest`               | Log error, is_processing = false                       |
| `EmbedderListo(embedder)` | `setup`                     | Activa app.embedder, RAG e ingesta disponibles         |
| `WhisperModelListo(path)` | `setup`                     | Activa app.whisper_model_path, transcripción disponible|

### Campos relevantes de `App`
```rust
pub settings: Settings               // config cargada de settings.toml
pub mode: InputMode                  // modo actual
pub chat_input: TextInput            // buffer de texto para Insert
pub messages: Vec<String>            // Log/Chat visible
pub scroll: u16                      // scroll del panel Log
pub active_pane: u8                  // 0=RAG, 1=Archivos, 2=Log
pub auto_validate: bool              // true: envía directo; false: muestra en Review (default: true)

// Panel RAG (izquierda arriba)
pub libros: Vec<String>              // tablas lancedb existentes
pub libros_state: ListState          // estado ratatui de la lista
pub selected_sources: HashSet<usize> // índices seleccionados para RAG

// Panel Archivos (izquierda abajo)
pub archivos: Vec<String>            // archivos .md/.excalidraw encontrados recursivamente
pub archivos_state: ListState
pub selected_file: Option<usize>     // archivo a actualizar (uno solo, toggle)

// Popups
pub popup_input: TextInput           // input compartido por AddBookPopup y AddKeyPopup
pub popup_error_msg: Option<String>  // error de validación en el popup activo
pub is_processing: bool              // true durante ingesta PDF

// Canal async
pub action_tx: UnboundedSender<AppAction>
pub action_rx: UnboundedReceiver<AppAction>

// Modelos (None hasta que los AppAction de setup lleguen)
pub embedder: Option<Arc<Embedder>>
pub whisper_model_path: Option<PathBuf>

// Grabación
pub recording_start: Option<Instant>    // para calcular tiempo restante por segmento
pub stop_signal: Arc<AtomicBool>        // detener grabación
pub pause_signal: Arc<AtomicBool>       // pausar segmento actual
pub is_paused: bool                     // estado UI (barra muestra ⏸ PAUSADO en amarillo)
pub current_transcription: Option<String>
pub recording_path: PathBuf             // $TMPDIR/voice-note-captura.wav (WAV final concatenado)
pub recording_segments: Vec<PathBuf>    // $TMPDIR/voice-note-seg-{N}.wav
```

---

## Arranque y Setup de Modelos

`App::new()` no bloquea esperando los modelos:

1. Carga settings, escanea archivos, lista tablas lancedb
2. Lanza `tokio::spawn(setup::startup(cache_dir, settings, tx))`
3. `startup()` ejecuta en secuencia:
   - Verifica `sox` en `$PATH`
   - Verifica `whisper-cli` en `$PATH`
   - Carga API keys
   - Descarga Whisper y embedder **en paralelo** con `tokio::join!`
4. Cuando terminan, envían `EmbedderListo` y `WhisperModelListo` por el canal
5. Si todo OK: `"Todo listo. Presiona [r] para empezar a grabar."`

Si la descarga o carga falla, el error aparece en el Log y la app continúa (sin RAG/ingesta si falla embedder, sin transcripción si falla Whisper).

---

## Flujo Principal: Voz → Archivo

```
[r] Normal
  → start_recording()
      reset_recording_state() + mode = Record + recording_start = now
      spawn_recording_segment() → spawn_blocking(sox -q -d -r 16000 -c 1 -b 16 ...)
          ↓ SegmentEnd::Stopped → AppAction::RecordingStopped
          ↓ SegmentEnd::Paused  → AppAction::SegmentPaused
  
  [p] Record (pausa)
  → toggle_pause_recording() → pause_signal = true, is_paused = true
      ↓ SegmentPaused → on_segment_paused() → pause_signal = false
  
  [p] Record (reanudar)
  → toggle_pause_recording() → pause_signal = false, is_paused = false
      → spawn_recording_segment() (nuevo segmento)
  
  [Enter] Record
  → stop_recording() → stop_signal = true
      ↓ RecordingStopped (si mode==Record)
  → start_transcription()
      concat_segments(seg0..N → captura.wav) + cleanup_segments()
      spawn_blocking(whisper-cli -m {model} -f {wav} -l {lang} -nt --no-prints)
          ↓ AppAction::TranscriptionReady(text)
  → handle_transcription(text)
      ├─ auto_validate=true  → accept_and_send()   [mode = Processing]
      └─ auto_validate=false → mode = Review

accept_and_send():
  1. RAG (si selected_sources no vacío y embedder disponible):
       query_tables() → embed pregunta → busca tablas → top-k chunks
  2. build_prompt(transcripción, rag_ctx?, (nombre, contenido)?)
  3. system_instruction() (esquema JSON para md/excalidraw)
  4. Google AI (por cada key):
       modelos_disponibles(key) → gemma + gemini
       solicitud() → itera modelos → parsea JSON → AiResponse
       Si cuota agotada (429/quota/exhausted): rota a siguiente key
  5. AppAction::AiResponseReady(response)
      → write_output(): sobreescribe archivo existente o crea nuevo
      → scan_files(): refresca lista recursiva
      → mode = Normal
```

---

## Grabación de Audio (`src/asr/audio.rs`)

```
sox -q -d -r 16000 -c 1 -b 16 -e signed-integer {seg_path} trim 0 {remaining_secs}
```

- Graba en segmentos individuales (`voice-note-seg-N.wav` en `$TMPDIR`)
- Poll de `stop_signal` y `pause_signal` cada 100ms en un thread separado
- Al detectar señal: 1500ms de drain → `kill -INT <pid>` → WAV cerrado correctamente
- Al detener: todos los segmentos se concatenan con `sox seg0 seg1 ... out.wav` (o copia si hay uno solo)
- Al cancelar (`Esc`): `stop_signal=true`, `mode=Normal` en UI; la tarea bloqueante enviará `RecordingStopped` que `main.rs` ignorará porque `mode != Record`; segmentos limpiados tras 3s (`tokio::time::sleep`)

**`SegmentEnd`:** `Stopped` | `Paused` | `MaxDuration`

---

## Transcripción (`src/asr/transcriber.rs`)

```
whisper-cli -m {model_path} -f {wav_path} -l {language} -nt --no-prints
```

- `-nt`: sin timestamps en el output
- `--no-prints`: suprime mensajes de carga del modelo
- Filtra líneas vacías, une con espacios

---

## Gestión de API Keys

```
[g] Normal → AddKeyPopup
  → Enter → confirm_key_popup()
      1. Valida que no esté vacía
      2. Lee ~/.config/voice-note/.env → encuentra siguiente GEMINI_KEY_N libre
      3. Appends "GEMINI_KEY_N=<valor>\n" al archivo
      4. unsafe { std::env::set_var(...) } — disponible inmediatamente en el proceso
      5. Log: "✅ GEMINI_KEY_N guardada."

[p] Normal → print_keys(app)
      Lee de ~/.config/voice-note/.env (no de env vars)
      Log: "🔑 GEMINI_KEY_N: {8 chars}..." por cada key
```

`leer_keys_del_archivo()` en `orchestrator.rs` parsea líneas con prefijo `GEMINI_KEY_` o `GEMINI_API_KEY`.

---

## Flujo de Ingesta PDF

```
[a] Normal → AddBookPopup
  → Enter → confirm_popup()
      shellexpand::tilde + path.is_file() (si falla: popup_error_msg)
      embedder disponible (si no: popup_error_msg)
      is_processing = true → Normal
      tokio::spawn → procesar_nuevo_pdf()
          1. pdf_oxide: abrir PDF, iterar páginas
          2. chunk_text_per_page() (1000 chars, overlap 200)
          3. JoinSet con max_concurrent_tasks: spawn_blocking(embedder.embed(batch))
          4. Recoge tensores en orden (índice preservado)
          5. Database::build_record_batch() → Arrow RecordBatch
          6. Database::save_table() → lancedb en ~/.local/share/voice-note/lancedb/
          AppAction::IngestCompletado(table_name)
              → libros.push(table_name) + is_processing = false
```

Progreso en Log: `📄 Iniciando` → `páginas/fragmentos` → `🔢 Vectorizando X%` → `💾 Guardando en BD`.

---

## Google AI: Selección de Modelos

`modelos_disponibles()` en `google_ai/models.rs` pagina `/v1beta/models` y filtra:
- Solo modelos con soporte `generateContent`
- Excluye: tts, image, robotics, computer, embedding, latest
- **Gemma**: ordena por versión desc, luego por tamaño de parámetros desc
- **Gemini**: elimina variantes preview/exp si existe versión estable equivalente; deduplica versiones con fecha

`solicitud()` en `google_ai/solicitud.rs` itera la lista (Gemma primero, luego Gemini):
- **Gemma**: concatena `system_instruction + "\n\n" + prompt` en un único `contents[0]` (no soporta `systemInstruction`)
- **Gemini**: usa campo separado `systemInstruction`
- Ambos: `generationConfig: { temperature: 1 }`
- Si `429` / `quota` / `exhausted`: `error_type: "requires_key_rotation"` → rota key
- Respuesta: strips `` ```json `` fences → `serde_json::from_str::<AiResponse>`

Respuesta esperada en JSON:
```json
{ "tipo": "md" | "excalidraw", "nombre": "nombre_snake_case", "contenido": "..." }
```

---

## Atajos de Teclado

La barra inferior en modo Normal muestra únicamente `Auto ✓/✗  [h] Ayuda`. Todos los atajos se consultan con `h`.

### Modo Normal
| Tecla     | Acción                                             |
|-----------|----------------------------------------------------|
| `r`       | Iniciar grabación                                  |
| `m`       | Toggle auto/manual validación                      |
| `a`       | Abrir popup para añadir PDF                        |
| `g`       | Abrir popup para añadir Gemini API key             |
| `p`       | Imprimir keys en el Log (primeros 8 caracteres)    |
| `j` / `k` | Navegar lista activa (wrapping) o scroll del Log   |
| `Espacio` | Toggle selección (RAG source o archivo de trabajo) |
| `Tab`     | Cambiar panel activo (RAG → Archivos → Log → RAG)  |
| `h`       | Abrir pantalla de ayuda                            |
| `q`       | Salir                                              |

### Modo Record
| Tecla   | Acción                                          |
|---------|-------------------------------------------------|
| `Enter` | Detener grabación y transcribir                 |
| `p`     | Pausar / reanudar grabación (multi-segmento)    |
| `Esc`   | Cancelar grabación (descarta el audio)          |

### Modo Transcribing / Processing
| Tecla     | Acción                         |
|-----------|--------------------------------|
| `Tab`     | Cambiar panel activo           |
| `j` / `k` | Navegar lista activa o scroll  |

### Modo Review
| Tecla   | Acción                          |
|---------|---------------------------------|
| `Enter` | Aceptar y enviar a IA           |
| `i`     | Editar transcripción (→ Insert) |
| `Esc`   | Descartar                       |

### Modo Insert
| Tecla          | Acción                            |
|----------------|-----------------------------------|
| `Esc`          | Confirmar edición y → Review      |
| `←` / `→`     | Mover cursor                      |
| `Backspace`    | Borrar carácter                   |
| Cualquier char | Insertar                          |

### Modo AddBookPopup / AddKeyPopup
| Tecla   | Acción                                 |
|---------|----------------------------------------|
| `Enter` | Confirmar                              |
| `Esc`   | Cancelar                               |
| Edición | Igual que Insert (soporta `~/`)        |

### Modo Help
| Tecla              | Acción        |
|--------------------|---------------|
| `Esc` / `h` / `q` | Cerrar ayuda  |

---

## Diagrama de Modos

```
[*] ──────────────────────────── Normal
                                   │ r
                                   ▼
                               Record ──Esc──► Normal
                               │  │ p(pausa/reanudar)
                               │  └── is_paused toggle
                               │ Enter
                               ▼
                          Transcribing
                          (automático)
                        /              \
            auto=false /                \ auto=true
                      ▼                 ▼
                   Review          Processing ──► Normal
                  /  |  \              ▲
             Esc /   |i  \ Enter       │
                /    ▼    \            │
               ↓   Insert  └───────────┘
            Normal    │ Esc
                      ▼
                    Review

Normal ──a──► AddBookPopup ──Esc──► Normal
                 │ Enter (ruta válida + embedder listo)
                 ▼
             Normal (ingesta en background)

Normal ──g──► AddKeyPopup ──Esc──► Normal
                 │ Enter
                 ▼
             Normal (key guardada en .env)

Normal ──h──► Help ──Esc/h/q──► Normal
```

---

## Layout TUI

```
┌─────────────────┬────────────────────────────────────┐
│ RAG Sources     │                                    │
│ [x] libro1      │  Log / Chat                        │
│ [ ] libro2      │  (scrollable, panel 2)             │
│                 │                                    │
├─────────────────┤                                    │
│ Archivos        │                                    │
│ > nota.md       │                                    │
│   diag.excal    │                                    │
├─────────────────┴────────────────────────────────────┤
│ Barra de estado (varía por modo)                     │
└──────────────────────────────────────────────────────┘
```

- Panel activo tiene borde **verde**. `Tab` cicla RAG → Archivos → Log → RAG.
- `j`/`k` navegan la lista activa en paneles 0/1; hacen scroll en panel 2 (Log).
- Barra inferior en Normal: `Auto ✓/✗  ⏳ Indexando PDF...  [h] Ayuda` (el indicador de ingesta solo aparece si `is_processing = true`).
- `AddBookPopup`: modal centrado (60% ancho, borde amarillo).
- `AddKeyPopup`: modal centrado (60% ancho, borde cyan).
- `Help`: overlay centrado con todos los atajos organizados por modo (borde cyan).
- `Paste` (`Event::Paste`): soportado en Insert, AddBookPopup y AddKeyPopup (strips `\n`/`\r` en popups).

---

## Respuesta IA y Archivos de Salida

- **Archivo nuevo**: IA sugiere nombre snake_case → siempre `{nombre}.md` (tanto para `md` como para `mermaid`)
- **`tipo = "mermaid"`**: el contenido se envuelve en ```` ```mermaid\n...\n``` ```` antes de escribir — Obsidian lo renderiza nativamente
- **Archivo existente** (seleccionado en panel Archivos): IA recibe contenido completo y devuelve versión actualizada → sobreescribe
- `append_raw_log()` guarda respuestas brutas en `voice-note-debug.log` para debugging
- `scan_files()` busca únicamente `*.md` **recursivamente** en el directorio actual al inicio y después de cada guardado

---

## CI/CD — Release Automático

Archivo: `.github/workflows/release.yml`

**Trigger:** push de un tag de versión:
```bash
git tag v1.2.3
git push origin v1.2.3
```

**Pipeline:**
1. Checkout
2. `apt-get install protobuf-compiler` — requerido por dependencias de lancedb
3. Intel OneAPI MKL — requerido por `candle-core` con feature `mkl`; configura `MKLROOT` y `LD_LIBRARY_PATH`
4. `dtolnay/rust-toolchain@stable`
5. `actions/cache@v4` — caché de `~/.cargo/registry` keyed en `Cargo.lock`
6. `cargo build --release`
7. Renombra a `voice-note-linux-x86_64`
8. `softprops/action-gh-release@v2` — crea Release con `generate_release_notes: true`

**Target:** solo Linux x86_64. macOS Apple Silicon no es compatible con el feature `mkl`; requeriría cambiar a `accelerate`.

---

## Dependencias Externas (binarios del sistema)

- **`sox`**: grabación de audio. Debe estar en `$PATH`.
- **`whisper-cli`**: transcripción. Debe estar en `$PATH`.

---

## Comandos Útiles

```bash
cargo check           # Verificar sin compilar
cargo run             # Ejecutar (desde cualquier directorio)
cargo build --release # Compilar optimizado
```

---

## Archivos y Directorios en Runtime

| Ruta | Descripción |
|------|-------------|
| `~/.config/voice-note/settings.toml` | Configuración del usuario (creado en primer arranque) |
| `~/.config/voice-note/.env` | API keys de Gemini (`GEMINI_KEY_1`, `GEMINI_KEY_2`, ...) |
| `~/.local/share/voice-note/lancedb/` | Base de datos vectorial (lancedb) |
| `~/.cache/voice-note/` | Caché de modelos: embeddings (~120 MB) + Whisper (~820 MB) |
| `$TMPDIR/voice-note-captura.wav` | WAV final concatenado de la última grabación |
| `$TMPDIR/voice-note-seg-{N}.wav` | Segmentos individuales (eliminados tras transcripción) |
| `voice-note-debug.log` | Log de respuestas brutas de la API (directorio de trabajo) |
| `./*.md` | Archivos generados en el directorio de trabajo actual |
