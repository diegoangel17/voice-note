use crate::rag::db::Database;
use crate::rag::embedder::Embedder;
use crate::rag::chunks::ChunkData;
use crate::config::Settings;
use anyhow::Result;
use std::sync::Arc;

pub async fn query_tables(
    pregunta: &str,
    tablas: &[String],
    settings: &Settings,
    embedder: Arc<Embedder>,
) -> Result<Vec<ChunkData>> {
    // Vectorizamos la pregunta
    let question = pregunta.to_string();
    let embedder_clone = Arc::clone(&embedder);
    let embedding_tensor =
        tokio::task::spawn_blocking(move || embedder_clone.embed(vec![question])).await??;
    // Convertimos el tensor en un slice de f32
    let dim_32 = embedder.dimension() as i32;
    let flat_vec = embedding_tensor.flatten_all()?.to_vec1::<f32>()?;

    let database = Database::new(&settings.db_path, dim_32);

    let mut all_results = Vec::new();

    for table_name in tablas {
        if let Ok(results) = database
            .search_table(table_name, &flat_vec, settings.limit_per_table)
            .await
        {
            all_results.extend(results);
        }
    }

    // Ordenamos por distancia ascendente (menor distancia L2 = más similitud)
    all_results.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));

    let mut final_chunks = Vec::new();
    // Extraemos solo los chunks correspondientes a los mejores "final_limit" resultados
    for (_dist, chunk) in all_results.into_iter().take(settings.limit_context_final) {
        final_chunks.push(chunk);
    }

    Ok(final_chunks)
}
