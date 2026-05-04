use crate::config::Settings;
use crate::rag::chunks::chunk_text_per_page;
use crate::rag::db::Database;
use crate::rag::embedder::Embedder;
use crate::rag::sanitize::sanitize_table_name;
use crate::ui::app::AppAction;
use anyhow::Result;
use pdf_oxide::api::Pdf;
use std::path::Path;
use std::sync::Arc;
use tokio::sync::mpsc::UnboundedSender;
use tokio::task::JoinSet;

pub async fn procesar_nuevo_pdf(
    file_path: String,
    settings: Settings,
    tx: UnboundedSender<AppAction>,
    embedder: Arc<Embedder>,
) -> Result<()> {
    let path = Path::new(&file_path);
    let source_name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();

    let _ = tx.send(AppAction::Log(format!("📄 Iniciando: {}", source_name)));

    let mut doc = Pdf::open(path)?;
    let num_pages = doc.page_count()? as usize;

    let mut all_chunks = Vec::new();
    let mut global_id_counter = 1;
    for i in 0..num_pages {
        if let Ok(text) = doc.to_text(i) {
            let chunks = chunk_text_per_page(
                &text,
                (i + 1) as i32,
                &source_name,
                1000,
                200,
                &mut global_id_counter,
            );
            all_chunks.extend(chunks);
        }
    }

    if all_chunks.is_empty() {
        let _ = tx.send(AppAction::IngestError(
            "El PDF no contiene texto legible (posiblemente son imágenes escaneadas).".to_string(),
        ));
        return Ok(());
    }

    let _ = tx.send(AppAction::Log(format!(
        "   {} páginas → {} fragmentos, vectorizando...",
        num_pages,
        all_chunks.len()
    )));

    let dim_32 = embedder.dimension() as i32;
    let database = Database::new(&settings.db_path, dim_32);
    let total_batches = (all_chunks.len() + settings.batch_size - 1) / settings.batch_size;

    let mut batch_iter = all_chunks.chunks(settings.batch_size).enumerate();
    let mut set = JoinSet::new();

    for _ in 0..settings.max_concurrent_tasks {
        if let Some((i, batch)) = batch_iter.next() {
            let embedder_clone = Arc::clone(&embedder);
            let texts: Vec<String> = batch.iter().map(|c| c.text.clone()).collect();
            set.spawn_blocking(move || (i, embedder_clone.embed(texts)));
        }
    }

    let mut resultados_embeddings: Vec<Option<_>> =
        std::iter::repeat_with(|| None).take(total_batches).collect();
    let mut procesados = 0usize;
    let mut last_quarter = 0usize;

    while let Some(res) = set.join_next().await {
        procesados += 1;
        let curr_quarter = (procesados * 4) / total_batches.max(1);
        if curr_quarter > last_quarter || procesados == total_batches {
            last_quarter = curr_quarter;
            let percent = (procesados * 100) / total_batches.max(1);
            let _ = tx.send(AppAction::Log(format!("🔢 Vectorizando... {}%", percent)));
        }

        let (index, embeddings_result) = res.expect("Hilo de embedding falló");
        let tensor = embeddings_result?;
        resultados_embeddings[index] = Some(tensor);

        if let Some((next_i, next_batch)) = batch_iter.next() {
            let embedder_clone = Arc::clone(&embedder);
            let texts: Vec<String> = next_batch.iter().map(|c| c.text.clone()).collect();
            set.spawn_blocking(move || (next_i, embedder_clone.embed(texts)));
        }
    }

    let mut batches_db = Vec::new();
    for (i, batch_data) in all_chunks.chunks(settings.batch_size).enumerate() {
        let embeddings = resultados_embeddings[i].take().unwrap();
        batches_db.push(database.build_record_batch(batch_data, &embeddings)?);
    }

    let _ = tx.send(AppAction::Log("💾 Guardando en base de datos...".to_string()));
    let table_name =
        sanitize_table_name(&path.file_stem().unwrap_or_default().to_string_lossy());
    database.save_table(&table_name, batches_db).await?;

    let _ = tx.send(AppAction::IngestCompletado(table_name));
    Ok(())
}
