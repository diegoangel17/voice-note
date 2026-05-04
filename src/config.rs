use anyhow::{anyhow, bail, Result};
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

impl Default for Settings {
    fn default() -> Self {
        Self {
            model_path_whisper: "~/Modelos/ggml-large-v3-turbo.bin".to_string(),
            language: "es".to_string(),
            max_recording_secs: 600,
            embedding_model_path: "./src/model".to_string(),
            db_path: "data/lancedb".to_string(),
            limit_per_table: 5,
            limit_context_final: 10,
            max_concurrent_tasks: 4,
            batch_size: 32,
        }
    }
}

pub fn load_settings() -> Result<Settings> {
    let config = Config::builder()
        .add_source(config::File::with_name("settings"))
        .build()?;
    
    config.try_deserialize::<Settings>().map_err(|e| anyhow!(e))
}

pub fn load_api_keys() -> Result<Vec<String>> {
    dotenvy::dotenv().ok();
    
    let mut keys = Vec::new();
    let mut i = 1;
    while let Ok(key) = std::env::var(format!("GEMINI_KEY_{}", i)) {
        if !key.trim().is_empty() {
            keys.push(key);
        }
        i += 1;
    }
    
    if keys.is_empty() {
        if let Ok(key) = std::env::var("GEMINI_API_KEY") {
            if !key.trim().is_empty() {
                keys.push(key);
            }
        }
    }

    if keys.is_empty() {
        bail!("No se encontraron API keys de Gemini. Configura GEMINI_KEY_1 o GEMINI_API_KEY en .env");
    }
    
    Ok(keys)
}
