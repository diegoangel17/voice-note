use anyhow::Result;
use crate::google_ai::types::AiResponse;

pub fn write_output(response: &AiResponse, selected_file: Option<&str>) -> Result<String> {
    if let Some(existing) = selected_file {
        std::fs::write(existing, &response.contenido)?;
        Ok(existing.to_string())
    } else {
        let ext = if response.tipo == "excalidraw" { "excalidraw" } else { "md" };
        let filename = format!("{}.{}", response.nombre, ext);
        std::fs::write(&filename, &response.contenido)?;
        Ok(filename)
    }
}
