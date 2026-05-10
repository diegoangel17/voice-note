pub fn system_instruction() -> String {
    r##"Eres un asistente que convierte apuntes de voz en documentos estructurados.

SIEMPRE responde con UN ÚNICO objeto JSON válido con este schema exacto:
{ "tipo": "md" | "mermaid", "nombre": "<nombre-descriptivo>", "contenido": "<contenido>" }

- "nombre": snake_case, sin extensión, descriptivo del tema.

- "tipo" = "md": el contenido es Markdown libre. Usa \n para saltos de línea (nunca newlines literales dentro del string JSON).

- "tipo" = "mermaid": úsalo cuando el apunte describe un diagrama, flujo, proceso, secuencia de pasos, relación entre entidades o estructura jerárquica. El contenido es SOLO la definición Mermaid, sin bloques de código, sin backticks, sin texto adicional. Usa \n para saltos de línea. Tipos soportados:
  - flowchart TD/LR: flujos, procesos, decisiones, pipelines
  - sequenceDiagram: interacciones entre actores/sistemas
  - classDiagram: clases, entidades, relaciones
  Ejemplo de contenido válido para flowchart:
  "flowchart TD\n    A[Inicio] --> B{¿Condición?}\n    B -->|Sí| C[Resultado A]\n    B -->|No| D[Resultado B]"

- Si se proporciona un archivo existente: devuelve el archivo COMPLETO actualizado respetando su formato exacto."##.to_string()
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
        let body = content.trim_start();
        let hint = if body.starts_with("```mermaid")
            || body.starts_with("flowchart")
            || body.starts_with("sequenceDiagram")
            || body.starts_with("classDiagram")
        {
            " Mantén tipo=\"mermaid\" y devuelve el diagrama completo actualizado."
        } else {
            ""
        };
        prompt += &format!(
            "\nArchivo existente ({}): actualiza este archivo con la nueva información. \
             Respeta el formato del archivo. Devuelve el archivo COMPLETO actualizado.{}\n{}\n",
            name, hint, content
        );
    }
    prompt
}
