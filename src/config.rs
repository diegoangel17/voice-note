use anyhow::{anyhow, bail, Context, Result};
use config::{Config, File};
use directories::ProjectDirs;
use serde::Deserialize;
use std::path::PathBuf;

pub struct AppPaths {
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
}

pub fn get_app_paths() -> Result<AppPaths> {
    let dirs = ProjectDirs::from("com", "voice-note", "voice-note")
        .context("No se pudo determinar el directorio de usuario")?;

    let config_dir = dirs.config_dir().to_path_buf();
    let data_dir = dirs.data_dir().to_path_buf();
    let cache_dir = dirs.cache_dir().to_path_buf();

    std::fs::create_dir_all(&config_dir)?;
    std::fs::create_dir_all(data_dir.join("lancedb"))?;
    std::fs::create_dir_all(&cache_dir)?;

    Ok(AppPaths { config_dir, data_dir, cache_dir })
}

#[derive(Deserialize, Clone)]
pub struct Settings {
    // ASR
    pub model_path_whisper: String,
    pub language: String,
    pub max_recording_secs: u64,
    // Embedder
    pub model_path_embedder: String,
    // RAG (ajustables, db_path es auto-resuelto)
    pub db_path: String,
    pub limit_per_table: usize,
    pub limit_context_final: usize,
    pub max_concurrent_tasks: usize,
    pub batch_size: usize,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            model_path_whisper: String::new(),
            language: "es".to_string(),
            max_recording_secs: 600,
            model_path_embedder: String::new(),
            db_path: String::new(),
            limit_per_table: 5,
            limit_context_final: 10,
            max_concurrent_tasks: 4,
            batch_size: 32,
        }
    }
}

/// Resuelve la ruta de un modelo: si `custom_path` no está vacío se expande `~`,
/// si está vacío se usa `cache_dir/default_name`.
pub fn resolve_model_path(
    custom_path: &str,
    cache_dir: &std::path::Path,
    default_name: &str,
) -> PathBuf {
    if custom_path.is_empty() {
        cache_dir.join(default_name)
    } else {
        PathBuf::from(shellexpand::tilde(custom_path).into_owned())
    }
}

pub fn load_settings() -> Result<Settings> {
    let paths = get_app_paths()?;
    let settings_path = paths.config_dir.join("settings.toml");

    if !settings_path.exists() {
        std::fs::write(
            &settings_path,
            "# ASR\n\
             language = \"es\"\n\
             max_recording_secs = 600\n\
             \n\
             # Modelos (dejar vacío para descarga automática en ~/.cache/voice-note/)\n\
             # model_path_whisper = \"\"\n\
             # model_path_embedder = \"\"\n\
             \n\
             # RAG (ajuste avanzado)\n\
             max_concurrent_tasks = 4\n\
             batch_size = 32\n\
             limit_per_table = 5\n\
             limit_context_final = 10\n",
        )?;
    }

    let mut settings: Settings = Config::builder()
        .add_source(File::from(settings_path).required(false))
        .set_default("model_path_whisper", "")?
        .set_default("language", "es")?
        .set_default("max_recording_secs", 600_i64)?
        .set_default("model_path_embedder", "")?
        .set_default("db_path", "")?
        .set_default("limit_per_table", 5_i64)?
        .set_default("limit_context_final", 10_i64)?
        .set_default("max_concurrent_tasks", 4_i64)?
        .set_default("batch_size", 32_i64)?
        .build()?
        .try_deserialize()
        .map_err(|e| anyhow!(e))?;

    // db_path siempre se resuelve desde XDG, ignorando cualquier valor en settings.toml
    settings.db_path = paths.data_dir.join("lancedb").to_string_lossy().into_owned();

    Ok(settings)
}

pub fn load_api_keys() -> Result<Vec<String>> {
    // Primero buscar en ~/.config/voice-note/.env
    if let Ok(paths) = get_app_paths() {
        let env_path = paths.config_dir.join(".env");
        if env_path.exists() {
            dotenvy::from_path(&env_path).ok();
        }
    }
    // Fallback: .env en el directorio actual (desarrollo)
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
        bail!(
            "No se encontraron API keys de Gemini. \
             Configura GEMINI_KEY_1 en ~/.config/voice-note/.env"
        );
    }

    Ok(keys)
}
