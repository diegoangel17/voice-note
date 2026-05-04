use crate::ui::app::ProgressUpdate;
use crate::utils::chunks::ChunkData;
use anyhow::Result;
use futures_util::StreamExt; // Para manejar el flujo de datos
use reqwest::Client;
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc::UnboundedSender;

#[derive(Serialize)]
struct OllamaRequest {
    model: String,
    prompt: String,
    stream: bool,
}

#[derive(Deserialize)]
struct OllamaChunk {
    response: String,
    done: bool,
}

#[derive(Clone)]
pub struct OllamaClient {
    base_url: String,
    model: String,
    client: Client,
}

impl OllamaClient {
    pub fn new(base_url: String, model: String) -> Self {
        Self {
            base_url,
            model,
            client: Client::new(),
        }
    }

    pub async fn preguntar_streaming(
        &self,
        pregunta: &str,
        contexto: &[ChunkData],
        tx: UnboundedSender<ProgressUpdate>, // Canal para enviar trozos a la UI
    ) -> Result<()> {
        let fragmentos_str: Vec<String> = contexto
            .iter()
            .map(|c| format!("Doc: {} | Pág: {}\n{}", c.source, c.page, c.text))
            .collect();

        let contexto_unido = fragmentos_str.join("\n\n---\n\n");
        let prompt_final = format!(
            "Contexto:\n{}\n\nPregunta: {}\n\nUsa los fragmentos del contexto para resolver la pregunta:",
            contexto_unido, pregunta
        );

        let req_body = OllamaRequest {
            model: self.model.clone(),
            prompt: prompt_final,
            stream: true, // Activamos el modo stream
        };

        let res = self
            .client
            .post(&format!("{}/api/generate", self.base_url))
            .json(&req_body)
            .send()
            .await?;

        // Obtenemos el flujo de bytes de la respuesta
        let mut stream = res.bytes_stream();

        while let Some(item) = stream.next().await {
            let chunk_bytes = item?;
            // Ollama envía objetos JSON línea por línea
            if let Ok(chunk_data) = serde_json::from_slice::<OllamaChunk>(&chunk_bytes) {
                // Enviamos el trozo de texto a la UI a través del canal existente
                let _ = tx.send(ProgressUpdate::LlmChunk(chunk_data.response));

                if chunk_data.done {
                    break;
                }
            }
        }

        Ok(())
    }
}
