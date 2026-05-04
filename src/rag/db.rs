use anyhow::Result;
use arrow_array::{FixedSizeListArray, Float32Array, Int32Array, RecordBatch, StringArray};
use arrow_schema::{DataType, Field, Schema};
use candle_core::Tensor;
use lancedb::connect;
use lancedb::query::{ExecutableQuery, QueryBase};
use std::sync::Arc;

use crate::rag::chunks::ChunkData;

pub struct Database {
    uri: String,
    dim: i32,
    schema: Arc<Schema>,
}

impl Database {
    pub fn new(uri: &str, dim: i32) -> Self {
        let schema = Arc::new(Schema::new(vec![
            Field::new("id", DataType::Int32, false),
            Field::new("source", DataType::Utf8, false),
            Field::new("page", DataType::Int32, false),
            Field::new("text", DataType::Utf8, false),
            Field::new(
                "vector",
                DataType::FixedSizeList(Arc::new(Field::new("item", DataType::Float32, true)), dim),
                false,
            ),
        ]));

        Self {
            uri: uri.to_string(),
            dim: dim as i32,
            schema,
        }
    }

    pub fn build_record_batch(
        &self,
        batch_chunks: &[ChunkData],
        batch_embeddings: &Tensor,
    ) -> Result<RecordBatch> {
        let flat_vec = batch_embeddings.flatten_all()?.to_vec1::<f32>()?;
        let vector_array = Float32Array::from(flat_vec);
        let fsl_array = FixedSizeListArray::try_new(
            Arc::new(Field::new("item", DataType::Float32, true)),
            self.dim,
            Arc::new(vector_array),
            None,
        )?;

        let ids: Vec<i32> = batch_chunks.iter().map(|c| c.id).collect();
        let sources: Vec<String> = batch_chunks.iter().map(|c| c.source.clone()).collect();
        let pages: Vec<i32> = batch_chunks.iter().map(|c| c.page).collect();
        let texts_arr: Vec<String> = batch_chunks.iter().map(|c| c.text.clone()).collect();

        let batch_record = RecordBatch::try_new(
            self.schema.clone(),
            vec![
                Arc::new(Int32Array::from(ids)),
                Arc::new(StringArray::from(sources)),
                Arc::new(Int32Array::from(pages)),
                Arc::new(StringArray::from(texts_arr)),
                Arc::new(fsl_array),
            ],
        )?;

        Ok(batch_record)
    }

    pub async fn save_table(&self, table_name: &str, batches: Vec<RecordBatch>) -> Result<()> {
        let db = connect(&self.uri).execute().await?;
        let batch_iter =
            arrow_array::RecordBatchIterator::new(batches.into_iter().map(Ok), self.schema.clone());
        let boxed_reader: Box<dyn arrow_array::RecordBatchReader + Send> = Box::new(batch_iter);

        db.create_table(table_name, boxed_reader).execute().await?;

        Ok(())
    }

    pub async fn search_table(
        &self,
        table_name: &str,
        query_vector: &[f32],
        limit: usize,
    ) -> Result<Vec<(f32, ChunkData)>> {
        let db = connect(&self.uri).execute().await?;
        let table = db.open_table(table_name).execute().await?;

        let mut results = table
            .query()
            .nearest_to(query_vector)?
            .limit(limit)
            .execute()
            .await?;

        let mut chunks = Vec::new();
        use futures_util::StreamExt;

        while let Some(batch) = results.next().await {
            let batch = batch?;

            let distances = batch
                .column_by_name("_distance")
                .unwrap()
                .as_any()
                .downcast_ref::<arrow_array::Float32Array>()
                .unwrap();
            let ids = batch
                .column_by_name("id")
                .unwrap()
                .as_any()
                .downcast_ref::<arrow_array::Int32Array>()
                .unwrap();
            let sources = batch
                .column_by_name("source")
                .unwrap()
                .as_any()
                .downcast_ref::<arrow_array::StringArray>()
                .unwrap();
            let pages = batch
                .column_by_name("page")
                .unwrap()
                .as_any()
                .downcast_ref::<arrow_array::Int32Array>()
                .unwrap();
            let texts = batch
                .column_by_name("text")
                .unwrap()
                .as_any()
                .downcast_ref::<arrow_array::StringArray>()
                .unwrap();

            for i in 0..batch.num_rows() {
                chunks.push((
                    distances.value(i),
                    ChunkData {
                        id: ids.value(i),
                        source: sources.value(i).to_string(),
                        page: pages.value(i),
                        text: texts.value(i).to_string(),
                    },
                ));
            }
        }

        Ok(chunks)
    }
}
