use crate::db::Database;
use crate::engine::embedder::Embedder;
use crate::ui::app::ProgressUpdate;
use crate::utils::chunks::chunk_text_per_page;
use crate::utils::sanitize_table::sanitize_table_name;
use crate::utils::settings::Settings;
use anyhow::Result;
use pdf_oxide::api::Pdf;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;
use std::sync::Arc;
use tokio::sync::mpsc::UnboundedSender;
use tokio::task::JoinSet;

pub async fn procesar_nuevo_pdf(
    file_path: String,
    settings: Settings,
    tx: UnboundedSender<ProgressUpdate>,
    embedder: Arc<Embedder>,
) -> Result<()> {
    let path = Path::new(&file_path);
    let source_name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();

    let _ = tx.send(ProgressUpdate::Iniciando(source_name.clone()));

    // 1. Cargar PDF
    let mut doc = Pdf::open(path)?;
    let num_pages = doc.page_count()? as usize;

    // 2. Fragmentar
    let mut all_chunks = Vec::new();
    let mut global_id_counter = 1;
    for i in 0..num_pages {
        let _ = tx.send(ProgressUpdate::ExtrayendoTexto {
            actual: i + 1,
            total: num_pages,
        });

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
        let _ = tx.send(ProgressUpdate::Error(
            "El PDF no contiene texto legible (posiblemente son imágenes escaneadas).".to_string(),
        ));
        return Ok(());
    }
    // 3. Vectorizar
    let dim_32 = embedder.dimension() as i32;
    let database = Database::new(&settings.db_path, dim_32);
    let chunks_slice = all_chunks.chunks(settings.batch_size);
    let total_batches = chunks_slice.len();

    let mut set = JoinSet::new();

    // Convertimos el iterador en uno mutable para poder avanzar manualmente
    let mut batch_iter = chunks_slice.enumerate();

    // Llenamos el JoinSet solo hasta el límite permitido
    //(unicamente lanza las primera tarea marcadas por max_concurrent_task)
    for _ in 0..settings.max_concurrent_tasks {
        if let Some((i, batch)) = batch_iter.next() {
            let embedder_clone = Arc::clone(&embedder);
            let texts: Vec<String> = batch.iter().map(|c| c.text.clone()).collect();

            set.spawn_blocking(move || {
                let result = embedder_clone.embed(texts);
                (i, result)
            });
        }
    }
    /*Crea un Vec de total_batches posiciones inicializadas en None.
    Sirve para guardar cada tensor en su posición correcta,
     ya que los threads pueden terminar en cualquier orden. */
    let mut resultados_embeddings = std::iter::repeat_with(|| None)
        .take(total_batches)
        .collect::<Vec<_>>();

    let mut procesados = 0;

    // Cuando una tarea termine introduce la siguiente
    while let Some(res) = set.join_next().await {
        procesados += 1;

        let _ = tx.send(ProgressUpdate::Vectorizando {
            actual: procesados,
            total: total_batches,
        });

        let (index, embeddings_result) = res.expect("El hilo de CPU falló de forma crítica");
        let tensor = embeddings_result?;
        resultados_embeddings[index] = Some(tensor);

        if let Some((next_i, next_batch)) = batch_iter.next() {
            let embedder_clone = Arc::clone(&embedder);
            let texts: Vec<String> = next_batch.iter().map(|c| c.text.clone()).collect();

            set.spawn_blocking(move || {
                let result = embedder_clone.embed(texts);
                (next_i, result)
            });
        }
    }
    // Construye los RecordBatches para la BD
    let mut batches_db = Vec::new();
    for (i, batch_data) in all_chunks.chunks(settings.batch_size).enumerate() {
        let embeddings = resultados_embeddings[i].take().unwrap();
        batches_db.push(database.build_record_batch(batch_data, &embeddings)?);
    }

    // Guardar en LanceDB
    let _ = tx.send(ProgressUpdate::GuardandoBD);
    let table_name = sanitize_table_name(&path.file_stem().unwrap_or_default().to_string_lossy());
    database.save_table(&table_name, batches_db).await?;

    // Registrar en TXT
    let mut file = OpenOptions::new()
        .append(true)
        .create(true)
        .open("data/libros_registrados.txt")?;
    writeln!(file, "{}", table_name)?;

    let _ = tx.send(ProgressUpdate::Completado(table_name));

    Ok(())
}
