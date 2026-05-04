use anyhow::Result;
use hf_hub::api::tokio::ApiBuilder;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::mpsc::UnboundedSender;

use crate::rag::embedder::Embedder;
use crate::ui::app::AppAction;

const MODEL_ID: &str = "sentence-transformers/paraphrase-multilingual-MiniLM-L12-v2";

pub async fn setup_embedder(cache_dir: PathBuf, tx: UnboundedSender<AppAction>) {
    let _ = tx.send(AppAction::Log("🔍 Verificando modelo de embeddings...".to_string()));

    match descargar_y_cargar(cache_dir, &tx).await {
        Ok(embedder) => {
            let _ = tx.send(AppAction::EmbedderListo(Arc::new(embedder)));
        }
        Err(e) => {
            let _ = tx.send(AppAction::Log(format!(
                "❌ No se pudo cargar el modelo de embeddings: {}. RAG e ingesta PDF desactivados.",
                e
            )));
        }
    }
}

async fn descargar_y_cargar(
    cache_dir: PathBuf,
    tx: &UnboundedSender<AppAction>,
) -> Result<Embedder> {
    let api = ApiBuilder::new().with_cache_dir(cache_dir).build()?;
    let repo = api.model(MODEL_ID.to_string());

    let _ = tx.send(AppAction::Log("   config.json...".to_string()));
    let config_file = repo.get("config.json").await?;

    let _ = tx.send(AppAction::Log("   tokenizer.json...".to_string()));
    let tokenizer_file = repo.get("tokenizer.json").await?;

    let _ = tx.send(AppAction::Log(
        "   model.safetensors (~120 MB, puede tardar en la primera descarga)...".to_string(),
    ));
    let model_file = repo.get("model.safetensors").await?;

    let _ = tx.send(AppAction::Log("   Cargando modelo en memoria...".to_string()));

    let embedder = tokio::task::spawn_blocking(move || {
        Embedder::from_files(&model_file, &config_file, &tokenizer_file)
    })
    .await??;

    Ok(embedder)
}
