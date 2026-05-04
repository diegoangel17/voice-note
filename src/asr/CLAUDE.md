# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project Overview

CLI de Speech-to-Text local en Rust. Es un orquestador delgado: graba audio con `sox` y delega la transcripción a `whisper-cli` (whisper.cpp) sobre el modelo GGML Whisper-large-v3-turbo. Imprime el texto reconocido a stdout.

La inferencia con candle se descartó tras evaluar — degeneraba en español y consumía minutos por chunk en CPU. whisper.cpp resuelve ambos problemas con el mismo modelo en formato GGML.

## Commands

```bash
cargo build --release      # compila (~3s, sin deps pesadas)
cargo run --release        # graba con micrófono y transcribe
cargo run --release a.wav  # transcribe un WAV existente, sin grabar
cargo test                 # tests
cargo clippy               # lint
cargo fmt                  # format
```

**Requisitos del sistema:**

```bash
sudo pacman -S sox          # captura de audio
yay -S whisper.cpp          # provee el binario `whisper-cli`

# Modelo GGML (esperado en ~/Modelos/ggml-large-v3-turbo.bin):
mkdir -p ~/Modelos && curl -L -o ~/Modelos/ggml-large-v3-turbo.bin \
  https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo.bin
```

## Architecture

```
src/
├── main.rs         — Orquesta: sox graba captura.wav → whisper-cli transcribe → stdout
├── audio.rs        — Lanza sox como subproceso, ENTER o timeout detiene vía SIGINT
└── transcriber.rs  — Lanza whisper-cli como subproceso, captura stdout y limpia líneas
```

### Flujo de ejecución

1. Si se pasa un WAV como argumento, se salta la grabación.
2. `audio::record("captura.wav", max_duration)` — sox abre el dispositivo por defecto en 16 kHz mono 16-bit. ENTER en stdin o el `trim 0 N` interno de sox finalizan la grabación. Se envía SIGINT (vía `kill -INT <pid>`) para que sox cierre el header del WAV correctamente.
3. `transcriber::transcribe(wav, model, "es")` invoca `whisper-cli -m <model> -f <wav> -l es -nt`, dejando que whisper.cpp imprima su progreso por stderr y capturando stdout como el texto transcrito.
4. El texto se imprime en stdout; los indicadores `[*] …` van a stderr.

### Decisiones de diseño relevantes

- **Delegación a CLIs maduros**: tanto sox (captura) como whisper.cpp (inferencia) se invocan como procesos externos en lugar de reimplementar su lógica en Rust. La preferencia es consistente con `feedback_external_tools.md` en memoria.
- **SIGINT a sox**: `Child::kill()` envía SIGKILL en Unix y dejaría el WAV con header inválido. Se usa el binario `kill` con `-INT` para que sox finalice limpiamente.
- **Modelo GGML, no safetensors**: whisper.cpp usa su propio formato (cuantizado opcional). El `model.safetensors` original ya no se utiliza.
- **`-nt` (no timestamps)**: la salida es texto plano sin marcas temporales, ideal para piping a otros comandos.

## Dependencies

| Crate | Uso |
|---|---|
| `anyhow 1` | Manejo de errores |

Eso es todo — sin candle, sin tokio, sin tokenizers. La complejidad vive en los dos binarios externos.

## Configuración

Constantes en `src/main.rs`:

- `MAX_RECORDING` — duración máxima de grabación (600 s).
- `MODEL_PATH` — ruta al GGML (`~/Modelos/ggml-large-v3-turbo.bin`).
- `LANGUAGE` — código ISO ("es", "en", etc.) que se pasa a `whisper-cli -l`.
- `CAPTURE_WAV` — nombre del archivo donde sox escribe la captura.
