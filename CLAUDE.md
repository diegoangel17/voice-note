# voice-note — Documentación del Proyecto

TUI en Rust que graba voz → transcribe con Whisper → (opcionalmente) enriquece con RAG → envía a Google AI (Gemma/Gemini) → genera o actualiza archivos `.md` o `.excalidraw` en el directorio de trabajo. Puede ejecutarse desde cualquier directorio.

---

## Stack Tecnológico

| Componente        | Tecnología                                          |
|-------------------|-----------------------------------------------------|
| Lenguaje          | Rust (edition 2024)                                 |
| TUI               | `ratatui` + `crossterm`                             |
| Grabación         | `sox` (subprocess)                                  |
| Transcripción     | `whisper-cli` (subprocess)                          |
| Embeddings        | `candle` (BERT local, `paraphrase-multilingual-MiniLM-L12-v2`) |
| Descarga modelos  | `hf-hub` (Hugging Face, caché automática)           |
| Base de datos     | `lancedb` (vectorial, local)                        |
| Extracción PDF    | `pdf_oxide`                                         |
| IA generativa     | Google AI API (Gemma primero, Gemini como fallback) |
| Async             | `tokio`                                             |
| Rutas del sistema | `directories` (XDG en Linux, equivalente en macOS/Windows) |
| Configuración     | `config` + `settings.toml` + `dotenvy` + `.env`    |

---

## Estructura de Módulos

```
src/
├── main.rs              # Bucle TUI: render → drenar canal async → eventos de teclado
├── config.rs            # AppPaths, Settings, load_settings(), load_api_keys()
├── setup.rs             # setup_embedder(): descarga hf-hub + carga Embedder en background
├── prompts.rs           # system_instruction() + build_prompt()
├── output.rs            # write_output(): crear/actualizar archivos .md/.excalidraw
├── orchestrator.rs      # Pipeline completo: grabación → transcripción → RAG → IA → archivo
├── asr/
│   ├── audio.rs         # record(): sox subprocess con stop_signal externo
│   └── transcriber.rs   # transcribe(): whisper-cli subprocess
├── google_ai/
│   ├── types.rs         # ModelosDisponibles + AiResponse
│   ├── models.rs        # modelos_disponibles(): paginación + filtrado de modelos
│   └── solicitud.rs     # solicitud(): envío con fallback por modelo y key
├── rag/
│   ├── chunks.rs        # ChunkData + chunk_text_per_page()
│   ├── db.rs            # Database: schema Arrow, save_table(), search_table()
│   ├── embedder.rs      # Embedder: from_files() + new(), embed(), masked pooling + L2 norm
│   ├── search.rs        # query_tables(): vectoriza → busca → ordena → top-k
│   ├── ingest.rs        # procesar_nuevo_pdf(): PDF → chunks → embeddings → lancedb
│   └── sanitize.rs      # sanitize_table_name(): normaliza nombre para lancedb
└── ui/
    ├── app.rs           # App (estado central), InputMode, AppAction
    ├── ui.rs            # Render TUI: layout, paneles, popup, barra de estado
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
| Caché modelos hf-hub | `~/.cache/voice-note/` | `~/Library/Caches/voice-note/` |
| WAV temporal | `$TMPDIR/voice-note-captura.wav` | ídem |

`get_app_paths()` en `src/config.rs` crea los directorios si no existen.

Los archivos `.md` y `.excalidraw` de salida se generan en el **directorio de trabajo actual** (comportamiento intencional).

---

## Configuración

### `~/.config/voice-note/settings.toml`

Creado automáticamente con valores por defecto en el primer arranque. Solo contiene campos configurables por el usuario:

```toml
# ASR
model_path_whisper = "~/Modelos/ggml-large-v3-turbo.bin"
language = "es"
max_recording_secs = 600

# RAG (ajuste avanzado)
max_concurrent_tasks = 4
batch_size = 32
limit_per_table = 5
limit_context_final = 10
```

`db_path` **no aparece en settings.toml** — siempre se resuelve automáticamente desde `AppPaths::data_dir`.

### `~/.config/voice-note/.env`

```
GEMINI_KEY_1=...
GEMINI_KEY_2=...   # opcional, rotación automática si hay cuota agotada
```

`load_api_keys()` busca primero en `~/.config/voice-note/.env`, luego en el directorio actual como fallback (útil en desarrollo). Falla si no encuentra ninguna key.

### Modelo de embeddings

**`sentence-transformers/paraphrase-multilingual-MiniLM-L12-v2`** (~120 MB)

Se descarga automáticamente via `hf-hub` en el primer arranque. No requiere configuración manual. La caché de hf-hub evita re-descargas. Archivos necesarios: `model.safetensors`, `tokenizer.json`, `config.json`.

---

## Estado Central (`src/ui/app.rs`)

### `InputMode`
| Modo            | Descripción                                                      |
|-----------------|------------------------------------------------------------------|
| `Normal`        | Navegación general                                               |
| `Record`        | Grabando audio con sox                                           |
| `Transcribing`  | Whisper procesando el WAV (bloquea input)                        |
| `Review`        | Muestra transcripción antes de enviar (modo manual)              |
| `Insert`        | Editar la transcripción antes de enviar                          |
| `Processing`    | Esperando respuesta de Google AI (bloquea input)                 |
| `AddBookPopup`  | Modal para ingresar ruta de PDF a vectorizar                     |
| `AddKeyPopup`   | Modal para añadir una Gemini API key                             |
| `Help`          | Overlay de ayuda con todos los atajos organizados por modo       |

### `AppAction` (canal async → UI)
| Variante                  | Quién la envía              | Efecto en main loop                              |
|---------------------------|-----------------------------|--------------------------------------------------|
| `RecordingStopped`        | `asr::audio`                | Inicia transcripción                             |
| `TranscriptionReady(t)`   | `asr::transcriber`          | Muestra texto o envía directo según auto_validate|
| `AiResponseReady(r)`      | `google_ai::solicitud`      | Escribe archivo, refresca lista                  |
| `AiError(e)`              | orchestrator                | Log + vuelve a Normal                            |
| `Log(msg)`                | orchestrator / ingest / setup | Agrega mensaje al chat                         |
| `IngestCompletado(name)`  | `rag::ingest`               | Agrega libro a lista, is_processing = false      |
| `IngestError(e)`          | `rag::ingest` / orchestrator| Log error, is_processing = false                 |
| `EmbedderListo(embedder)` | `setup`                     | Activa app.embedder, RAG e ingesta disponibles   |

### Campos relevantes de `App`
```rust
pub messages: Vec<String>            // Log/Chat visible
pub scroll: u16                      // Scroll del panel Log
pub active_pane: u8                  // 0=RAG, 1=Archivos, 2=Log
pub auto_validate: bool              // true: envía directo; false: muestra en Review
pub selected_sources: HashSet<usize> // tablas lancedb seleccionadas para RAG
pub selected_file: Option<usize>     // archivo .md/.excalidraw a actualizar
pub is_processing: bool              // true durante ingesta de PDF
pub embedder: Option<Arc<Embedder>>  // None hasta que EmbedderListo llega por el canal
pub recording_path: PathBuf          // $TMPDIR/voice-note-captura.wav
pub popup_input: TextInput           // input compartido por AddBookPopup y AddKeyPopup
pub popup_error_msg: Option<String>  // error de validación mostrado en el popup activo
```

---

## Arranque y Setup del Modelo

`App::new()` no bloquea esperando el modelo. En cambio:

1. La TUI arranca inmediatamente con `embedder = None`
2. Se lanza `tokio::spawn(setup::setup_embedder(cache_dir, tx))` en background
3. `setup_embedder()` usa `hf-hub` tokio API para obtener los archivos (rápido si ya están en caché, descarga si es el primer arranque)
4. Progreso visible en el Log/Chat: `🔍 Verificando...` → archivos → `✅ Modelo listo`
5. Cuando termina, envía `AppAction::EmbedderListo(Arc<Embedder>)` por el canal
6. El main loop lo recibe y activa `app.embedder`

Si la descarga o carga falla, el error aparece en el Log/Chat y la app continúa sin RAG ni ingesta.

---

## Flujo Principal: Voz → Archivo

```
[r] Normal
  → start_recording()       spawn_blocking(sox) + stop_signal: Arc<AtomicBool>
      ↓ AppAction::RecordingStopped
  → start_transcription()   spawn_blocking(whisper-cli)
      ↓ AppAction::TranscriptionReady(text)
  → handle_transcription()
      ├─ auto_validate=true  → accept_and_send()  [modo Processing]
      └─ auto_validate=false → modo Review  [Enter/i/Esc]
          └─ [Enter] → accept_and_send()

accept_and_send():
  1. RAG (si selected_sources no vacío):
       query_tables() → embed pregunta → busca en tablas → top-k chunks
  2. build_prompt(transcripción, contexto_rag?, archivo_existente?)
  3. Google AI:
       modelos_disponibles(key) → Gemma primero, Gemini fallback
       solicitud() → itera modelos → parsea JSON → AiResponse
  4. AppAction::AiResponseReady(response)
      → write_output(): sobreescribe archivo existente o crea nuevo
      → scan_files(): refresca lista de archivos del directorio actual
```

---

## Gestión de API Keys

```
[g] Normal → AddKeyPopup  (borde cyan, título "Añadir Gemini API Key")
  → Enter → confirm_key_popup()
      1. Valida que no esté vacía
      2. Lee ~/.config/voice-note/.env para encontrar el siguiente número libre (GEMINI_KEY_N)
      3. Appends "GEMINI_KEY_N=<valor>\n" al archivo
      4. unsafe { std::env::set_var(...) }  — disponible inmediatamente en el proceso
      5. Muestra "✅ GEMINI_KEY_N guardada." en el Log

[p] Normal → print_keys(app)
      Lee DIRECTAMENTE de ~/.config/voice-note/.env (no de env vars, evita estado obsoleto)
      Muestra en Log: "🔑 GEMINI_KEY_N: {8 chars}..." por cada key
```

`leer_keys_del_archivo()` en orchestrator.rs parsea líneas con prefijo `GEMINI_KEY_` o `GEMINI_API_KEY`.

`popup_input` y `popup_error_msg` son campos compartidos reutilizados por `AddBookPopup` y `AddKeyPopup`.

---

## Flujo de Ingesta PDF

```
[a] Normal → AddBookPopup
  → Enter → confirm_popup()
      validar ruta (shellexpand::tilde + path.is_file())
      is_processing = true, vuelve a Normal
      tokio::spawn → procesar_nuevo_pdf()
          1. pdf_oxide: abrir PDF, contar páginas
          2. chunk_text_per_page() por página (1000 chars, overlap 200)
          3. JoinSet con max_concurrent_tasks: spawn_blocking(embedder.embed())
          4. Recoge tensores en orden (índice preservado)
          5. Database::build_record_batch() → Arrow RecordBatch
          6. Database::save_table() → lancedb en ~/.local/share/voice-note/lancedb/
          AppAction::IngestCompletado(table_name)
              → libros.push(table_name) + is_processing = false
```

Progreso enviado como `AppAction::Log` al chat: `📄 Iniciando` → `páginas/fragmentos` → `🔢 Vectorizando X%` → `💾 Guardando en BD`.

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
| `h`       | Abrir pantalla de ayuda (overlay completo)         |
| `q`       | Salir                                              |

### Modo Record
| Tecla   | Acción            |
|---------|-------------------|
| `Enter` | Detener grabación |
| `Esc`   | Cancelar          |

### Modo Review
| Tecla   | Acción                          |
|---------|---------------------------------|
| `Enter` | Aceptar y enviar a IA           |
| `i`     | Editar transcripción (→ Insert) |
| `Esc`   | Descartar                       |

### Modo Insert
| Tecla          | Acción                            |
|----------------|-----------------------------------|
| `Esc`          | Volver a Review con texto editado |
| `←` / `→`     | Mover cursor                      |
| `Backspace`    | Borrar carácter                   |
| Cualquier char | Insertar                          |

### Modo AddBookPopup
| Tecla   | Acción                                 |
|---------|----------------------------------------|
| `Enter` | Confirmar ruta e iniciar vectorización |
| `Esc`   | Cancelar                               |
| Edición | Igual que Insert (soporta `~/`)        |

### Modo AddKeyPopup
| Tecla   | Acción                                         |
|---------|------------------------------------------------|
| `Enter` | Guardar key en `~/.config/voice-note/.env`     |
| `Esc`   | Cancelar                                       |
| Edición | Igual que Insert                               |

### Modo Help
| Tecla          | Acción              |
|----------------|---------------------|
| `Esc` / `h` / `q` | Cerrar ayuda    |

---

## Diagrama de Modos

```
[*] ──────────────────────────── Normal
                                   │ r
                                   ▼
                               Record ──Esc──► Normal
                                   │ Enter
                                   ▼
                            Transcribing
                            (automático)
                          /              \
              auto=false /                \ auto=true
                        ▼                 ▼
                     Review          Processing ──► Normal
                    /  |  \              ▲
               Esc /   |i  \ Enter      │
                  /    ▼    \           │
                 ↓   Insert  └──────────┘
              Normal    │ Esc
                        ▼
                      Review

Normal ──a──► AddBookPopup ──Esc──► Normal
                   │ Enter (ruta válida)
                   ▼
               Normal (ingesta en background)

Normal ──g──► AddKeyPopup ──Esc──► Normal
                   │ Enter
                   ▼
               Normal (key guardada en .env)

Normal ──h──► Help ──Esc/h/q──► Normal
```

---

## Google AI: Selección de Modelos

`modelos_disponibles()` pagina `/v1beta/models` y filtra:
- Solo modelos con soporte `generateContent`
- Excluye: tts, image, robotics, embedding, latest
- **Gemma**: ordena por versión desc, luego por tamaño de parámetros desc
- **Gemini**: elimina variantes preview/exp si existe versión estable equivalente

`solicitud()` itera la lista (Gemma primero) y devuelve la primera respuesta exitosa. Si recibe 429 con "quota", rota a la siguiente key/modelo.

Respuesta esperada en JSON:
```json
{ "tipo": "md" | "excalidraw", "nombre": "nombre_snake_case", "contenido": "..." }
```

---

## Grabación de Audio (`src/asr/audio.rs`)

```
sox -d -r 16000 -c 1 -b 16 {recording_path} trim 0 {max_duration}
```
- `recording_path` = `$TMPDIR/voice-note-captura.wav`
- Monitorea `stop_signal: Arc<AtomicBool>` cada 100ms
- Al recibir señal: SIGINT a sox → cierra el WAV correctamente
- 2s de gracia antes de SIGKILL

---

## Transcripción (`src/asr/transcriber.rs`)

```
whisper-cli -m {model_path} -l {language} -nt {recording_path}
```
- `-nt`: sin timestamps
- Filtra líneas vacías y une el output con `\n`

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
- `Help`: overlay centrado (72% ancho, 28 líneas, borde cyan) generado por `render_help()` en ui.rs. Usa macros `row!` y `sep!` para construir `Vec<Line>` con `Span` estilizados (secciones en cyan+bold, teclas en yellow).

---

## Respuesta IA y Archivos de Salida

- **Archivo nuevo**: IA sugiere nombre en snake_case → `{nombre}.md` o `{nombre}.excalidraw` en el directorio actual
- **Archivo existente** (seleccionado en panel Archivos): IA recibe contenido completo y devuelve versión actualizada completa → sobreescribe
- **Conflicto de formato**: el prompt fuerza a respetar el formato del archivo seleccionado
- `scan_files()` busca `*.md` y `*.excalidraw` en el directorio actual al inicio y después de cada guardado

---

## Comandos Útiles

```bash
cargo check           # Verificar sin compilar
cargo run             # Ejecutar (desde cualquier directorio)
cargo build --release # Compilar optimizado
```

---

## CI/CD — Release Automático

Archivo: `.github/workflows/release.yml`

**Trigger:** push de un tag de versión:
```bash
git tag v1.2.3
git push origin v1.2.3
```
Esto inicia el workflow en GitHub, compila el binario y crea un Release con el archivo adjunto para descargar.

**Pipeline del workflow:**
1. Checkout del código fuente
2. `apt-get install intel-mkl` — requerido por `candle-core` con feature `mkl`
3. `dtolnay/rust-toolchain@stable` — fija la versión del compilador Rust
4. `actions/cache@v4` — caché de `~/.cargo/registry` keyed en `Cargo.lock` (~5-8 min con cache, ~20 min sin)
5. `cargo build --release` — compila el binario optimizado
6. `softprops/action-gh-release@v2` — sube `voice-note-linux-x86_64` al Release

**Target:** solo Linux x86_64. macOS Apple Silicon no es compatible con el feature `mkl` de candle; requeriría cambiar a `accelerate` en `Cargo.toml`.

**Si el build falla con `cannot find -lmkl_rt`:** reemplazar el paso de MKL por Intel oneAPI:
```yaml
- name: Install Intel MKL (OneAPI)
  run: |
    wget -qO- https://apt.repos.intel.com/intel-gpg-keys/GPG-PUB-KEY-INTEL-SW-PRODUCTS.PUB \
      | gpg --dearmor \
      | sudo tee /usr/share/keyrings/oneapi-archive-keyring.gpg > /dev/null
    echo "deb [signed-by=/usr/share/keyrings/oneapi-archive-keyring.gpg] https://apt.repos.intel.com/oneapi all main" \
      | sudo tee /etc/apt/sources.list.d/oneAPI.list
    sudo apt-get update
    sudo apt-get install -y intel-oneapi-mkl-devel
    echo "MKLROOT=/opt/intel/oneapi/mkl/latest" >> $GITHUB_ENV
```

---

## .gitignore

Excluye archivos que no deben ir al repo:
- `target/` — artefactos de compilación Rust
- `src/rag/model/`, `**/*.safetensors`, `**/*.bin`, `**/tokenizer.json` — modelo BERT (~458 MB), descargado automáticamente via hf-hub en runtime
- `data/` — base de datos vectorial LanceDB (datos de usuario, generada en runtime)
- `captura.wav` — audio temporal de grabación
- `settings.toml` — config personal, generada automáticamente con defaults en el primer arranque
- `.idea/` — archivos de IDE JetBrains

---

## Dependencias Externas (binarios del sistema)

- **`sox`**: grabación de audio. Debe estar en `$PATH`.
- **`whisper-cli`**: transcripción. Debe estar en `$PATH`.

---

## Archivos y Directorios en Runtime

| Ruta | Descripción |
|------|-------------|
| `~/.config/voice-note/settings.toml` | Configuración del usuario (creado en primer arranque) |
| `~/.config/voice-note/.env` | API keys de Gemini |
| `~/.local/share/voice-note/lancedb/` | Base de datos vectorial (lancedb) |
| `~/.cache/voice-note/` | Caché de modelos hf-hub (BERT ~120 MB) |
| `$TMPDIR/voice-note-captura.wav` | WAV temporal de la última grabación |
| `./*.md`, `./*.excalidraw` | Archivos generados en el directorio de trabajo actual |
