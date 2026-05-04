use anyhow::{Context, Result, anyhow};
use std::path::Path;
use std::process::{Command, Stdio};

/// Invoca `whisper-cli` (whisper.cpp) sobre el WAV indicado y devuelve el texto.
/// Equivalente a:
///   whisper-cli -m <model_path> -f <wav_path> -l <language> -nt
pub fn transcribe(wav_path: &Path, model_path: &Path, language: &str) -> Result<String> {
    let output = Command::new("whisper-cli")
        .arg("-m")
        .arg(model_path)
        .arg("-f")
        .arg(wav_path)
        .arg("-l")
        .arg(language)
        .arg("-nt")
        .arg("--no-prints")
        .stderr(Stdio::inherit())
        .output()
        .context("No se pudo lanzar 'whisper-cli'. Instálalo con: yay -S whisper.cpp")?;

    if !output.status.success() {
        return Err(anyhow!(
            "whisper-cli terminó con error (código {:?})",
            output.status.code()
        ));
    }

    let text = String::from_utf8(output.stdout)
        .context("la salida de whisper-cli no es UTF-8")?
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ");

    Ok(text)
}
