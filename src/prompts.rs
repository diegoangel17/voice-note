pub fn system_instruction() -> String {
    r#"Eres un asistente que convierte apuntes de voz en documentos estructurados.
    
    SIEMPRE responde en JSON válido con este schema exacto:
    { "tipo": "md" | "excalidraw", "nombre": "<nombre-descriptivo>", "contenido": "<contenido>" }
    
    - Si el usuario pide un documento markdown, tipo = "md"
    - Si el usuario pide un diagrama/esquema, tipo = "excalidraw" y contenido es JSON de Excalidraw válido
    - El nombre debe ser descriptivo del tema central, sin extensión, snake_case
    - Si se proporciona un archivo existente, DEBES respetar su formato (ignorar si el audio pide otro)
      y devolver el archivo COMPLETO actualizado con la nueva información
    
    [Ejemplos de formato md y excalidraw aquí]
    "#.to_string()
}

pub fn build_prompt(
    transcription: &str,
    rag_context: Option<&str>,
    existing_file: Option<(&str, &str)>,  // (nombre, contenido)
) -> String {
    let mut prompt = format!("Apunte de voz:\n{}\n", transcription);
    if let Some(ctx) = rag_context {
        prompt += &format!("\nContexto de referencia:\n{}\n", ctx);
    }
    if let Some((name, content)) = existing_file {
        prompt += &format!(
            "\nArchivo existente ({}): actualiza este archivo con la nueva información. \
             Respeta el formato del archivo. Devuelve el archivo COMPLETO actualizado.\n{}\n",
            name, content
        );
    }
    prompt
}
