pub fn sanitize_table_name(raw_name: &str) -> String {
    let table_name: String = raw_name
        .replace(" ", "_")
        .replace("-", "_")
        .replace("á", "a")
        .replace("Á", "A")
        .replace("é", "e")
        .replace("É", "E")
        .replace("í", "i")
        .replace("Í", "I")
        .replace("ó", "o")
        .replace("Ó", "O")
        .replace("ú", "u")
        .replace("Ú", "U")
        .replace("ü", "u")
        .replace("Ü", "U")
        .replace("ñ", "n")
        .replace("Ñ", "N")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect::<String>()
        .to_lowercase();

    // Si por algún motivo quedó vacío, le asignamos un nombre genérico
    if table_name.is_empty() {
        "pdf_document".to_string()
    } else {
        table_name
    }
}
