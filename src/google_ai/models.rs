
use regex::Regex;
use serde_json::Value;
use std::collections::{HashSet};

use crate::google_ai::types::*;

/// Verifica que una API key de Gemini sea válida intentando listar modelos.
pub async fn comprobar_api(api_key: &str) -> bool {
    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models?pageSize=1&key={}",
        api_key
    );

    let client = reqwest::Client::new();

    match client.get(&url).send().await {
        Ok(resp) => resp.status().is_success(),
        Err(_) => {
            false
        }
    }
}

/// Lista los modelos disponibles de Gemini y Gemma, filtrados.
pub async fn modelos_disponibles(api_key: &str) -> ModelosDisponibles {
    let client = reqwest::Client::new();
    let mut raw_gemini: Vec<String> = Vec::new();
    let mut raw_gemma: Vec<String> = Vec::new();
    let mut next_page_token: Option<String> = None;

    // Paginar sobre todos los modelos
    loop {
        let mut url = format!(
            "https://generativelanguage.googleapis.com/v1beta/models?pageSize=100&key={}",
            api_key
        );
        if let Some(ref token) = next_page_token {
            url.push_str(&format!("&pageToken={}", token));
        }

        let resp = match client.get(&url).send().await {
            Ok(r) => r,
            Err(e) => {
                return ModelosDisponibles {
                    gemini: vec![],
                    gemma: vec![],
                    error: Some(format!("Fallo crítico al conectar con Google GenAI: {}", e)),
                };
            }
        };

        if !resp.status().is_success() {
            return ModelosDisponibles {
                gemini: vec![],
                gemma: vec![],
                error: Some("Error al listar modelos de Gemini".to_string()),
            };
        }

        let body: Value = match resp.json().await {
            Ok(v) => v,
            Err(e) => {
                return ModelosDisponibles {
                    gemini: vec![],
                    gemma: vec![],
                    error: Some(format!("Error al parsear respuesta: {}", e)),
                };
            }
        };

        if let Some(models) = body["models"].as_array() {
            for model in models {
                let name = model["name"].as_str().unwrap_or("").to_lowercase();

                // Verificar si soporta generateContent
                let soporta_generate = model["supportedGenerationMethods"]
                    .as_array()
                    .map(|methods| {
                        methods.iter().any(|m| m.as_str() == Some("generateContent"))
                    })
                    .unwrap_or(false);

                if !soporta_generate {
                    continue;
                }

                // Filtrar modelos no deseados
                if ["tts", "image", "robotics", "computer", "embedding", "latest"]
                    .iter()
                    .any(|x| name.contains(x))
                {
                    continue;
                }

                let nombre_limpio = name.split('/').last().unwrap_or("").to_string();

                if name.contains("gemini") {
                    raw_gemini.push(nombre_limpio);
                } else if name.contains("gemma") {
                    raw_gemma.push(nombre_limpio);
                }
            }
        }

        next_page_token = body["nextPageToken"].as_str().map(|s| s.to_string());
        if next_page_token.is_none() {
            break;
        }
    }

    // ═══════════ Filtrado de modelos Gemini ═══════════
    let mut candidatos_gemini: Vec<String> = Vec::new();
    let mut gemini_estables: HashSet<String> = HashSet::new();

    // 1. Identificar modelos estables
    for m in &raw_gemini {
        if !["preview", "exp", "experimental"]
            .iter()
            .any(|s| m.contains(s))
        {
            gemini_estables.insert(m.clone());
        }
    }

    // 2. Filtrado principal
    let re_date = Regex::new(r"-(\d+)$").unwrap();

    for m in &raw_gemini {
        // Eliminación de modelos con fechas redundantes
        if let Some(caps) = re_date.find(m) {
            let base_name = &m[..caps.start()];
            if raw_gemini.contains(&base_name.to_string()) {
                continue;
            }
        }

        let es_variant = ["preview", "exp", "experimental"]
            .iter()
            .any(|s| m.contains(s));

        if !es_variant {
            candidatos_gemini.push(m.clone());
        } else {
            // Lógica para variantes
            let mut base_candidate = m.clone();
            for keyword in &["-preview", "-exp", "-experimental", "-latest"] {
                if let Some(pos) = base_candidate.find(keyword) {
                    base_candidate = base_candidate[..pos].to_string();
                    break;
                }
            }

            if gemini_estables.contains(&base_candidate) {
                continue;
            } else {
                candidatos_gemini.push(m.clone());
            }
        }
    }

    candidatos_gemini.sort();

    // ═══════════ Filtrado de modelos Gemma ═══════════
    let mut gemma_con_datos: Vec<(u32, i64, String)> = Vec::new();
    let re_size = Regex::new(r"-(\d+)b").unwrap();

    for modelo in &raw_gemma {
        let sin_prefijo = modelo.replace("gemma-", "");
        let partes: Vec<&str> = sin_prefijo.split('-').collect();
        if partes.is_empty() {
            continue;
        }

        let version_segment = partes[0];
        if version_segment.ends_with('n') {
            continue;
        }
        if !version_segment.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }

        let version_num = version_segment.parse::<u32>().unwrap_or(0);

        if let Some(caps) = re_size.captures(modelo) {
            let size: i64 = caps[1].parse().unwrap_or(0);
            gemma_con_datos.push((version_num, size, modelo.clone()));
        }
    }

    // Ordenamos la lista descendente:
    // 1ro por Versión (ej. 4 antes que 3)
    // 2do por Tamaño (ej. 31b antes que 26b, o 27b antes que 12b)
    gemma_con_datos.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));

    // Extraemos solo los nombres ya ordenados
    let candidatos_gemma: Vec<String> = gemma_con_datos
        .into_iter()
        .map(|(_, _, modelo)| modelo)
        .collect();

    ModelosDisponibles {
        gemini: candidatos_gemini,
        gemma: candidatos_gemma,
        error: None,
    }
}
