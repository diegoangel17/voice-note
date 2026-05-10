use anyhow::{Context, Result, anyhow};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

const DRAIN_GRACE: Duration = Duration::from_millis(1500);
const POLL_INTERVAL: Duration = Duration::from_millis(100);

/// Graba un único segmento WAV con sox hasta que `stop_signal` o `pause_signal` se activen,
/// o hasta alcanzar `max_duration`. Devuelve el motivo de terminación.
pub enum SegmentEnd {
    Stopped,
    Paused,
    MaxDuration,
}

pub fn record_segment(
    output_path: &Path,
    max_duration: Duration,
    stop_signal: Arc<AtomicBool>,
    pause_signal: Arc<AtomicBool>,
) -> Result<SegmentEnd> {
    let max_secs = max_duration.as_secs().max(1).to_string();

    let mut child = Command::new("sox")
        .args(["-q", "-d", "-r", "16000", "-c", "1", "-b", "16", "-e", "signed-integer"])
        .arg(output_path)
        .args(["trim", "0", &max_secs])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("No se pudo lanzar 'sox'. Instálalo con: sudo pacman -S sox")?;

    let pid = child.id();
    let max_polls = max_duration.as_millis() / POLL_INTERVAL.as_millis();

    let reason = {
        let stop = stop_signal.clone();
        let pause = pause_signal.clone();
        let handle = thread::spawn(move || -> SegmentEnd {
            for _ in 0..max_polls {
                if stop.load(Ordering::SeqCst) {
                    thread::sleep(DRAIN_GRACE);
                    let _ = Command::new("kill").args(["-INT", &pid.to_string()]).status();
                    return SegmentEnd::Stopped;
                }
                if pause.load(Ordering::SeqCst) {
                    thread::sleep(DRAIN_GRACE);
                    let _ = Command::new("kill").args(["-INT", &pid.to_string()]).status();
                    return SegmentEnd::Paused;
                }
                thread::sleep(POLL_INTERVAL);
            }
            SegmentEnd::MaxDuration
        });
        handle.join().unwrap_or(SegmentEnd::Stopped)
    };

    let status = child.wait()?;
    if !status.success()
        && !stop_signal.load(Ordering::SeqCst)
        && !pause_signal.load(Ordering::SeqCst)
    {
        return Err(anyhow!("sox terminó con error: {status}"));
    }

    Ok(reason)
}

/// Concatena una lista de segmentos WAV en un único archivo de salida usando sox.
pub fn concat_segments(segments: &[PathBuf], output: &Path) -> Result<()> {
    if segments.is_empty() {
        return Err(anyhow!("No hay segmentos de audio para concatenar"));
    }
    if segments.len() == 1 {
        std::fs::copy(&segments[0], output)
            .context("No se pudo copiar el segmento de audio")?;
        return Ok(());
    }

    let mut cmd = Command::new("sox");
    for seg in segments {
        cmd.arg(seg);
    }
    cmd.arg(output)
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    let status = cmd.spawn()?.wait()?;
    if !status.success() {
        return Err(anyhow!("sox falló al concatenar segmentos: {status}"));
    }
    Ok(())
}

/// Elimina los archivos de segmento temporales.
pub fn cleanup_segments(segments: &[PathBuf]) {
    for seg in segments {
        let _ = std::fs::remove_file(seg);
    }
}
