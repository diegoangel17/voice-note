# BibliotecAI — Contexto del Proyecto

## ¿Qué es este proyecto?

**BibliotecAI** es una aplicación de escritorio CLI (terminal) escrita en **Rust** que implementa un pipeline completo de **RAG (Retrieval-Augmented Generation)** local. Permite al usuario indexar libros en formato PDF y luego hacerles preguntas en lenguaje natural, recibiendo respuestas generadas por un LLM local (Ollama) enriquecidas con fragmentos relevantes extraídos de los documentos.

Todo corre localmente: no hay dependencias de APIs externas. El modelo de embeddings y la base de datos vectorial son locales.

---

## Stack Tecnológico

| Componente         | Tecnología                          |
|--------------------|--------------------------------------|
| Lenguaje           | Rust (edition 2024)                  |
| TUI (interfaz CLI) | `ratatui` + `crossterm`              |
| Embeddings         | `candle` (BERT local, BGE-Small)     |
| Base de datos      | `lancedb` (vectorial, local)         |
| Formato vectorial  | Apache Arrow (`arrow-array`, `arrow-schema`) |
| Extracción de PDF  | `pdf_oxide`                          |
| LLM               | Ollama (API local HTTP, streaming)   |
| Async runtime      | `tokio`                              |
| Configuración      | `config` + `settings.toml`           |

---

## Estructura de Módulos

```
src/
├── main.rs              # Punto de entrada: setup de terminal, bucle de eventos
├── db/
│   └── mod.rs           # Abstracción de LanceDB: schema Arrow, guardar y buscar tablas
├── engine/
│   ├── embedder.rs      # Carga modelo BERT local (candle), genera embeddings con masked pooling + L2 norm
│   ├── ingest.rs        # Pipeline de ingesta PDF: extracción → chunking → vectorización → guardado en BD
│   ├── modellm.rs       # Cliente Ollama: construcción de prompt RAG + streaming de respuesta
│   ├── search.rs        # Búsqueda vectorial: vectoriza pregunta → busca en tablas → ordena por distancia
│   └── mod.rs
├── ui/
│   ├── app.rs           # Estado central de la app (App), lógica de envío de mensajes y popups
│   ├── ui.rs            # Render TUI: layout, chat, lista de libros, barra de progreso, popup
│   ├── events.rs        # Manejo de teclado: modos Normal/Insert/AddBookPopup
│   ├── components.rs    # Componente TextInput reutilizable
│   └── mod.rs
└── utils/
    ├── chunks.rs        # Fragmentación de texto por página con solapamiento (overlap)
    ├── estados_rag.rs   # Máquina de estados: procesa mensajes del canal async → actualiza App
    ├── sanitize_table.rs # Sanitiza nombres de archivos para usar como nombres de tabla en LanceDB
    ├── settings.rs      # Carga de configuración desde settings.toml
    └── mod.rs
```

---

## Arquitectura y Flujo de Datos

### Ingesta de PDF
```
Usuario pega ruta PDF (popup)
  → confirm_popup() valida path
  → tokio::spawn lanza procesar_nuevo_pdf()
    → Extrae texto por página (pdf_oxide)
    → chunk_text_per_page() divide en fragmentos (1000 chars, overlap 200)
    → Embedder::embed() en spawn_blocking con concurrencia limitada (max_concurrent_tasks)
    → Database::save_table() guarda en LanceDB
    → Envía ProgressUpdate por canal mpsc → estados_rag() actualiza UI
```

### Consulta RAG
```
Usuario escribe pregunta → Enter
  → App::send_message()
    → tokio::spawn lanza query_tables()
      → Vectoriza pregunta (spawn_blocking)
      → Busca en tablas seleccionadas o todas (limit_per_table resultados cada una)
      → Ordena por distancia L2 ascendente, toma top limit_context_final
    → OllamaClient::preguntar_streaming()
      → Construye prompt con contexto + pregunta
      → POST /api/generate (stream=true)
      → Lee chunks NDJSON, envía LlmChunk por canal
      → estados_rag() concatena tokens en el último mensaje del chat
```

### Comunicación Async → UI
Toda la comunicación entre tareas async y la UI usa un canal `tokio::sync::mpsc::unbounded_channel`:
- **Sender** (`action_tx`): clonado a cada tarea async
- **Receiver** (`action_rx`): drenado en `estados_rag()` en cada frame (~60fps)

---

## Configuración (`settings.toml`)

```toml
max_concurrent_tasks = 4    # Hilos paralelos para embeddings
batch_size = 32             # Chunks por batch de embeddings
limit_per_table = 5         # Resultados por tabla en búsqueda vectorial
limit_context_final = 5     # Chunks finales enviados al LLM como contexto
model_path = "./src/model"  # Directorio del modelo BERT local
db_path = "data/lancedb"    # Directorio de la base de datos LanceDB
url = "http://localhost:11434"  # URL del servidor Ollama
modelo = "deepseek-r1:8b-6n"   # Modelo LLM en Ollama
```

---

## Modelo de Embeddings

El modelo BERT local vive en `src/model/` y contiene tres archivos requeridos:
- `model.safetensors` — pesos del modelo (~127 MB, BGE-Small)
- `tokenizer.json` — tokenizador
- `config.json` — configuración de arquitectura BERT

La dimensión del embedding se lee dinámicamente desde `config.hidden_size` y se usa para definir el schema de LanceDB.

**Técnica de pooling**: Masked average pooling (para excluir tokens de padding) seguido de normalización L2.

---

## Modos de la UI (`InputMode`)

| Modo           | Descripción                                         |
|----------------|------------------------------------------------------|
| `Normal`       | Navegación: `j/k` mueven lista de libros, `Space` selecciona/deselecciona fuente, `q` sale |
| `Insert`       | Escritura de pregunta en el chat input               |
| `AddBookPopup` | Modal para ingresar ruta de PDF a indexar            |

**Atajos principales:**
- `i` → entra a modo Insert (escribir pregunta)
- `a` → abre popup para añadir PDF
- `Enter` → en Insert: envía pregunta; en AddBookPopup: confirma ruta
- `Esc` → regresa a modo Normal
- `j/k` → navega lista de libros (modo Normal)
- `Space` → selecciona/deselecciona libro como fuente de búsqueda
- `↑/↓` → scroll del chat

---

## Schema de LanceDB

Cada PDF indexado genera una tabla independiente (nombre = `sanitize_table_name(stem_del_archivo)`).

```
Columnas:
  id      Int32    — ID único del chunk
  source  Utf8     — nombre del archivo fuente
  page    Int32    — número de página
  text    Utf8     — texto del fragmento
  vector  FixedSizeList<Float32>[dim]  — embedding
```

La columna `_distance` es generada automáticamente por LanceDB en los resultados de búsqueda.

---

## Patrones y Convenciones

- **Concurrencia**: Las operaciones de embedding (CPU-intensivo) usan `spawn_blocking`; las de I/O (LanceDB, Ollama HTTP) usan `async/await` normales.
- **Ingesta concurrente limitada**: El pipeline de ingesta usa un `JoinSet` para mantener exactamente `max_concurrent_tasks` tareas de embedding corriendo en paralelo con un patrón productor-consumidor manual.
- **Canal mpsc como bus de eventos**: Toda actualización de estado del pipeline fluye por `UnboundedSender<ProgressUpdate>` hacia la UI. Nunca se llama `await` desde handlers de UI.
- **Selección de fuentes**: Si `selected_sources` está vacío, se busca en **todos** los libros indexados.

---

## Comandos Útiles

```bash
# Compilar y ejecutar
cargo run

# Compilar optimizado
cargo build --release

# Verificar sin compilar
cargo check

# El binario requiere Ollama corriendo en localhost:11434
ollama serve
```

> **Nota**: El archivo `data/libros_registrados.txt` era el registro anterior de libros. Actualmente el sistema lee las tablas directamente desde LanceDB con `db.table_names()`, por lo que ese archivo ya no se usa para cargar la lista (aunque se sigue escribiendo en ingesta como log).

---

## Archivos a Ignorar / No Modificar

- `src/model/model.safetensors` — binario grande, no editar
- `data/lancedb/` — base de datos generada automáticamente
- `target/` — artefactos de compilación
- `run_check.rs`, `scratch.rs`, `test_db.rs` — archivos de prueba/scratch, no son parte del binario principal
