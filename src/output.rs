use anyhow::Result;
use std::io::Write;
use crate::google_ai::types::AiResponse;

pub fn write_output(response: &AiResponse, selected_file: Option<&str>) -> Result<String> {
    let content = if response.tipo == "mermaid" {
        format!("```mermaid\n{}\n```\n", response.contenido.trim())
    } else {
        response.contenido.clone()
    };

    if let Some(existing) = selected_file {
        std::fs::write(existing, &content)?;
        Ok(existing.to_string())
    } else {
        let filename = format!("{}.md", response.nombre);
        std::fs::write(&filename, &content)?;
        Ok(filename)
    }
}

pub fn append_raw_log(modelo: &str, motivo: &str, raw: &str) {
    let timestamp = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
    let entry = format!("## [{timestamp}] {modelo} — {motivo}\n\n{raw}\n\n---\n\n");
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open("voice-note-debug.log")
    {
        let _ = f.write_all(entry.as_bytes());
    }
}
