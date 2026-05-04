#[derive(Clone)]
pub struct ChunkData {
    pub id: i32,
    pub source: String,
    pub page: i32,
    pub text: String,
}

pub fn chunk_text_per_page(
    text: &str,
    page_number: i32,
    source: &str,
    size: usize,
    overlap: usize,
    start_id: &mut i32,
) -> Vec<ChunkData> {
    let mut chunks = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    let mut start = 0;

    while start < chars.len() {
        let end = (start + size).min(chars.len());

        let chunk_str: String = chars[start..end].iter().collect();
        // Solo guardamos si realmente hay texto válido
        if !chunk_str.trim().is_empty() {
            chunks.push(ChunkData {
                id: *start_id,
                source: source.to_string(),
                page: page_number,
                text: chunk_str,
            });
            *start_id += 1;
        }

        if end == chars.len() {
            break;
        }

        start += size - overlap;
    }

    chunks
}
