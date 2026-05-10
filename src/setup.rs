use anyhow::{Context, Result};
use futures_util::StreamExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::io::AsyncWriteExt;
use tokio::sync::mpsc::UnboundedSender;

use crate::config::Settings;
use crate::rag::embedder::Embedder;
use crate::ui::app::AppAction;

const WHISPER_MODEL_URL: &str =
    "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo.bin";
const WHISPER_FILENAME: &str = "ggml-large-v3-turbo.bin";

const EMBEDDER_REPO: &str = "sentence-transformers/paraphrase-multilingual-MiniLM-L12-v2";
const EMBEDDER_DIR: &str = "paraphrase-multilingual-MiniLM-L12-v2";
const EMBEDDER_FILES: [&str; 3] = ["config.json", "tokenizer.json", "model.safetensors"];

async fn descargar_y_cargar_embedder(
    cache_dir: &Path,
    settings: &Settings,
    tx: &UnboundedSender<AppAction>,
) -> Result<Embedder> {
    // Resolver directorio del modelo
    let model_dir = if settings.model_path_embedder.is_empty() {
        cache_dir.join(EMBEDDER_DIR)
    } else {
        PathBuf::from(shellexpand::tilde(&settings.model_path_embedder).into_owned())
    };
    std::fs::create_dir_all(&model_dir)?;

    // Descargar archivos que falten
    for filename in &EMBEDDER_FILES {
        let dest = model_dir.join(filename);
        if dest.exists() {
            let _ = tx.send(AppAction::Log(format!("   ✓ {}", filename)));
        } else {
            let url = format!(
                "https://huggingface.co/{}/resolve/main/{}",
                EMBEDDER_REPO, filename
            );
            descargar_archivo(&url, &dest, filename, tx).await?;
        }
    }

    let config_file = model_dir.join("config.json");
    let tokenizer_file = model_dir.join("tokenizer.json");
    let model_file = model_dir.join("model.safetensors");

    let _ = tx.send(AppAction::Log(
        "   Cargando modelo en memoria...".to_string(),
    ));

    let embedder = tokio::task::spawn_blocking(move || {
        Embedder::from_files(&model_file, &config_file, &tokenizer_file)
    })
    .await??;

    Ok(embedder)
}



// ── Arranque completo (secuencial) ───────────────────────────────────────

pub async fn startup(cache_dir: PathBuf, settings: Settings, tx: UnboundedSender<AppAction>) {
    use tokio::time::{sleep, Duration};
    let tick = Duration::from_millis(120);

    // 1. sox
    let sox_ok = which::which("sox").is_ok();
    let _ = tx.send(AppAction::Log(if sox_ok {
        "✅ sox encontrado.".into()
    } else {
        "❌ sox no encontrado en $PATH. La grabación no funcionará.".into()
    }));
    sleep(tick).await;

    // 2. whisper-cli
    let whisper_cli_ok = which::which("whisper-cli").is_ok();
    let _ = tx.send(AppAction::Log(if whisper_cli_ok {
        "✅ whisper-cli encontrado.".into()
    } else {
        "❌ whisper-cli no encontrado en $PATH. La transcripción no funcionará.".into()
    }));
    sleep(tick).await;

    // 3. API keys
    let keys_ok = match crate::config::load_api_keys() {
        Ok(keys) => {
            let _ = tx.send(AppAction::Log(format!(
                "✅ {} API key(s) de Gemini cargada(s).",
                keys.len()
            )));
            true
        }
        Err(_) => {
            let _ = tx.send(AppAction::Log(
                "⚠️  No se encontraron API keys de Gemini. Presiona [g] para añadir una.".into(),
            ));
            false
        }
    };
    sleep(tick).await;

    // 4. Modelos en paralelo — whisper y embedder al mismo tiempo
    let tx2 = tx.clone();
    let cache2 = cache_dir.clone();
    let settings2 = settings.clone();
    let (whisper_ok, embedder_ok) = tokio::join!(
        setup_whisper_inner(cache_dir, settings, &tx),
        setup_embedder_inner(cache2, settings2, &tx2),
    );

    // 5. Mensaje final solo cuando todo está listo
    if sox_ok && whisper_cli_ok && keys_ok && whisper_ok && embedder_ok {
        let _ = tx.send(AppAction::Log(
            "Todo listo. Presiona [r] para empezar a grabar.".into(),
        ));
    }
}

// Variantes internas que devuelven bool en lugar de enviar EmbedderListo/WhisperModelListo
// (los AppAction de activación se siguen enviando dentro)

async fn setup_whisper_inner(
    cache_dir: PathBuf,
    settings: Settings,
    tx: &UnboundedSender<AppAction>,
) -> bool {
    let _ = tx.send(AppAction::Log("🔍 Verificando modelo Whisper...".into()));
    let model_path =
        crate::config::resolve_model_path(&settings.model_path_whisper, &cache_dir, WHISPER_FILENAME);

    if model_path.exists() {
        let _ = tx.send(AppAction::Log(format!("   ✓ {}", model_path.display())));
        let _ = tx.send(AppAction::WhisperModelListo(model_path));
        return true;
    }

    if !settings.model_path_whisper.is_empty() {
        let _ = tx.send(AppAction::Log(format!(
            "❌ Modelo Whisper no encontrado en: {}. Verifica la ruta en settings.toml.",
            model_path.display()
        )));
        return false;
    }

    match descargar_archivo(WHISPER_MODEL_URL, &model_path, WHISPER_FILENAME, tx).await {
        Ok(()) => {
            let _ = tx.send(AppAction::WhisperModelListo(model_path));
            true
        }
        Err(e) => {
            let _ = tx.send(AppAction::Log(format!(
                "❌ No se pudo descargar el modelo Whisper: {}",
                e
            )));
            false
        }
    }
}

async fn setup_embedder_inner(
    cache_dir: PathBuf,
    settings: Settings,
    tx: &UnboundedSender<AppAction>,
) -> bool {
    let _ = tx.send(AppAction::Log("🔍 Verificando modelo de embeddings...".into()));
    match descargar_y_cargar_embedder(&cache_dir, &settings, tx).await {
        Ok(embedder) => {
            let _ = tx.send(AppAction::EmbedderListo(Arc::new(embedder)));
            true
        }
        Err(e) => {
            let _ = tx.send(AppAction::Log(format!(
                "❌ No se pudo cargar el modelo de embeddings: {}. RAG e ingesta PDF desactivados.",
                e
            )));
            false
        }
    }
}

// ── Descarga genérica con progreso ───────────────────────────────────────

async fn descargar_archivo(
    url: &str,
    dest: &Path,
    nombre: &str,
    tx: &UnboundedSender<AppAction>,
) -> Result<()> {
    let _ = tx.send(AppAction::Log(format!(
        "   ⬇ Descargando {}...",
        nombre
    )));

    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let resp = reqwest::get(url)
        .await
        .context(format!("Error al conectar para descargar {}", nombre))?;

    let status = resp.status();
    if !status.is_success() {
        anyhow::bail!("HTTP {} al descargar {}", status, nombre);
    }

    let total_size = resp.content_length();
    let mut stream = resp.bytes_stream();

    let part_path = dest.with_extension("part");
    let mut file = tokio::fs::File::create(&part_path).await?;

    let mut downloaded: u64 = 0;
    let mut last_pct: u64 = 0;

    while let Some(chunk) = stream.next().await {
        let chunk = chunk.context("Error leyendo datos de descarga")?;
        file.write_all(&chunk).await?;
        downloaded += chunk.len() as u64;

        if let Some(total) = total_size {
            let pct = (downloaded * 100) / total;
            if pct >= last_pct + 10 {
                last_pct = pct;
                let mb_down = downloaded / (1024 * 1024);
                let mb_total = total / (1024 * 1024);
                let _ = tx.send(AppAction::Log(format!(
                    "   ⬇ {} — {} / {} MB ({}%)",
                    nombre, mb_down, mb_total, pct
                )));
            }
        }
    }

    file.flush().await?;
    drop(file);

    // Renombrar .part → final (atómico en el mismo filesystem)
    tokio::fs::rename(&part_path, dest).await?;

    let _ = tx.send(AppAction::Log(format!("   ✅ {} descargado.", nombre)));
    Ok(())
}
