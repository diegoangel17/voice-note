use serde_json::{json, Value};
use crate::google_ai::types::AiResponse;
use crate::output::append_raw_log;
use tokio::sync::mpsc::UnboundedSender;
use crate::ui::app::AppAction;

pub async fn solicitud(
    key: &str,
    lista_modelos: &[String],
    prompt: &str,
    system_instruction: &str,
    tx: &UnboundedSender<AppAction>,
) -> Result<AiResponse, Value> {
    let client = reqwest::Client::new();

    let mut hubo_error_cuota = false;

    for modelo in lista_modelos {
        let url = format!(
            "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent?key={}",
            modelo, key
        );

        let _ = tx.send(AppAction::Log(format!("Intentando con: {}...", modelo)));

        let is_gemma = modelo.to_lowercase().contains("gemma");
        
        let body = if is_gemma {
            json!({
                "contents": [{ "parts": [{ "text": format!("{}\n\n{}", system_instruction, prompt) }] }],
                "generationConfig": { "temperature": 1 }
            })
        } else {
            json!({
                "systemInstruction": {
                    "parts": [{
                        "text": system_instruction
                    }]
                },
                "contents": [{ "parts": [{ "text": prompt }] }],
                "generationConfig": { "temperature": 1 }
            })
        };

        match client.post(&url).json(&body).send().await {
            Ok(resp) => {
                if resp.status().is_success() {
                    if let Ok(resp_json) = resp.json::<Value>().await {
                        let mut parsed_ok = false;
                        if let Some(parts) = resp_json["candidates"][0]["content"]["parts"].as_array() {
                            if let Some(last_part) = parts.last() {
                                if let Some(text) = last_part["text"].as_str() {
                                    let clean_text = strip_code_fences(text);

                                    if let Ok(ai_resp) = serde_json::from_str::<AiResponse>(clean_text) {
                                        let _ = tx.send(AppAction::Log(format!("Exito con {}", modelo)));
                                        return Ok(ai_resp);
                                    } else {
                                        let _ = tx.send(AppAction::Log(format!("{} respondio con JSON invalido.", modelo)));
                                        append_raw_log(modelo, "JSON invalido", clean_text);
                                        parsed_ok = true; // hubo texto, solo JSON malo — no es "sin texto"
                                    }
                                }
                            }
                        }
                        if !parsed_ok {
                            let _ = tx.send(AppAction::Log(format!("{} respondio sin texto extraible.", modelo)));
                            append_raw_log(modelo, "sin texto extraible", &resp_json.to_string());
                        }
                    } else {
                        let _ = tx.send(AppAction::Log(format!("{} respondio con JSON no parseable.", modelo)));
                        append_raw_log(modelo, "JSON no parseable de la API", "(respuesta no deserializable)");
                    }
                } else {
                    let status = resp.status().as_u16();
                    let error_text = resp.text().await.unwrap_or_default();

                    if status == 429
                        || error_text.to_lowercase().contains("quota")
                        || error_text.to_lowercase().contains("exhausted")
                    {
                        let _ = tx.send(AppAction::Log(format!("Cuota agotada en {} para esta key.", modelo)));
                        hubo_error_cuota = true;
                        continue;
                    }

                    let _ = tx.send(AppAction::Log(format!("Error en {} (status {}): {}", modelo, status, error_text)));
                    append_raw_log(modelo, &format!("HTTP {status}"), &error_text);
                }
            }
            Err(e) => {
                let _ = tx.send(AppAction::Log(format!("Error de conexion con {}: {}", modelo, e)));
            }
        }
    }

    if hubo_error_cuota {
        Err(json!({
            "error": "Cuota agotada en todos los modelos para esta key",
            "error_type": "requires_key_rotation",
            "message": "Solicitando cambio de key."
        }))
    } else {
        Err(json!({
            "error": "Ningun modelo pudo generar una respuesta valida",
            "error_type": "all_models_failed",
            "message": "Todos los modelos fallaron para esta key."
        }))
    }
}

fn strip_code_fences(text: &str) -> &str {
    let s = text.trim();
    // Quitar fence de apertura
    let s = s.strip_prefix("```json")
        .or_else(|| s.strip_prefix("```"))
        .unwrap_or(s)
        .trim_start();
    // Quitar fence de cierre
    s.strip_suffix("```").unwrap_or(s).trim()
}