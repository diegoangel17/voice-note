
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct ModelosDisponibles {
    pub gemini: Vec<String>,
    pub gemma: Vec<String>,
    pub error: Option<String>,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct AiResponse {
    pub tipo: String,       // "md" o "excalidraw"
    pub nombre: String,     // nombre sugerido
    pub contenido: String,  // contenido del archivo
}
