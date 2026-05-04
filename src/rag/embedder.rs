use anyhow::Result;
use candle_core::{Device, Tensor};
use candle_nn::VarBuilder;
use candle_transformers::models::bert::{BertModel, Config, DTYPE};
use std::path::Path;
use tokenizers::Tokenizer;

pub struct Embedder {
    model: BertModel,
    tokenizer: Tokenizer,
    device: Device,
    config: Config,
}

impl Embedder {
    pub fn from_files(model_file: &Path, config_file: &Path, tokenizer_file: &Path) -> Result<Self> {
        let device = Device::Cpu;

        let mut tokenizer =
            Tokenizer::from_file(tokenizer_file).map_err(anyhow::Error::msg)?;

        let _ = tokenizer.with_truncation(Some(tokenizers::TruncationParams {
            max_length: 512,
            ..Default::default()
        }));
        let _ = tokenizer.with_padding(Some(tokenizers::PaddingParams {
            strategy: tokenizers::PaddingStrategy::BatchLongest,
            ..Default::default()
        }));

        let config_str = std::fs::read_to_string(config_file)?;
        let config: Config = serde_json::from_str(&config_str)?;

        let vb = unsafe {
            VarBuilder::from_mmaped_safetensors(&[model_file], DTYPE, &device)?
        };

        let model = BertModel::load(vb, &config)?;

        Ok(Self { model, tokenizer, device, config })
    }

    pub fn new(model_path: &str) -> Result<Self> {
        let base = Path::new(model_path);
        Self::from_files(
            &base.join("model.safetensors"),
            &base.join("config.json"),
            &base.join("tokenizer.json"),
        )
    }

    pub fn embed(&self, chunks: Vec<String>) -> Result<Tensor> {
        let tokens = self
            .tokenizer
            .encode_batch(chunks, true)
            .map_err(anyhow::Error::msg)?;

        let padded_ids: Vec<Vec<u32>> = tokens.iter().map(|t| t.get_ids().to_vec()).collect();
        let attention_masks: Vec<Vec<u32>> = tokens
            .iter()
            .map(|t| t.get_attention_mask().to_vec())
            .collect();

        let token_ids = Tensor::new(padded_ids, &self.device)?;
        let token_type_ids = token_ids.zeros_like()?;

        let embeddings = self.model.forward(&token_ids, &token_type_ids, None)?;

        let mask_tensor = Tensor::new(attention_masks, &self.device)?
            .unsqueeze(2)?
            .to_dtype(candle_core::DType::F32)?;

        let sum = embeddings.broadcast_mul(&mask_tensor)?.sum(1)?;
        let counts = (mask_tensor.sum(1)? + 1e-9)?;
        let embeddings = sum.broadcast_div(&counts)?;

        let l2_norm = embeddings.sqr()?.sum_keepdim(1)?.sqrt()?;
        let normalized = embeddings.broadcast_div(&l2_norm)?;

        Ok(normalized)
    }

    pub fn dimension(&self) -> usize {
        self.config.hidden_size
    }
}
