use crate::Result;
use config::Config;
use serde::Deserialize;

#[derive(Deserialize, Clone)]
pub struct Settings {
    pub max_concurrent_tasks: usize,
    pub batch_size: usize,
    pub limit_per_table: usize,
    pub limit_context_final: usize,
    pub model_path: String,
    pub db_path: String,
    pub url: String,
    pub modelo: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            max_concurrent_tasks: 4,
            batch_size: 32,
            limit_per_table: 5,
            limit_context_final: 5,
            model_path: "./src/model".to_string(),
            db_path: "data/lancedb".to_string(),
            url: "http://localhost:11434".to_string(),
            modelo: "gemma4:e4b-6n".to_string(),
        }
    }
}

pub fn load_settings() -> Result<Settings> {
    let settings = Config::builder()
        .add_source(config::File::with_name("settings").required(false))
        .build()?
        .try_deserialize::<Settings>()
        .unwrap_or_default();

    Ok(settings)
}
