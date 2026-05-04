use anyhow::{Context, Result, anyhow};
use std::io;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

/// Graba con `sox` a 16 kHz mono PCM 16-bit y guarda el WAV en `output_path`.
/// Termina al activar `stop_signal` o al alcanzar `max_duration`.
pub fn record(output_path: &Path, max_duration: Duration, stop_signal: Arc<AtomicBool>) -> Result<()> {
    let max_secs = max_duration.as_secs().max(1).to_string();

    let mut child = Command::new("sox")
        .args([
            "-q", "-d", "-r", "16000", "-c", "1", "-b", "16", "-e", "signed-integer",
        ])
        .arg(output_path)
        .args(["trim", "0", &max_secs])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("No se pudo lanzar 'sox'. Instálalo con: sudo pacman -S sox")?;

    let pid = child.id();

    // Tiempo que dejamos a sox seguir leyendo después de recibir la señal,
    // para que drene el buffer de pipewire/ALSA (típicamente 1-2 s).
    // Sin esto, SIGINT corta el stream antes de leer los últimos segundos.
    const DRAIN_GRACE: Duration = Duration::from_millis(2000);

    {
        let stop_signal = stop_signal.clone();
        thread::spawn(move || {
            // Hacemos poll cada 100ms
            for _ in 0..(max_duration.as_millis() / 100) {
                if stop_signal.load(Ordering::SeqCst) {
                    thread::sleep(DRAIN_GRACE);
                    // SIGINT permite a sox finalizar el header del WAV; SIGKILL lo dejaría corrupto.
                    let _ = Command::new("kill")
                        .args(["-INT", &pid.to_string()])
                        .status();
                    break;
                }
                thread::sleep(Duration::from_millis(100));
            }
        });
    }

    let status = child.wait()?;
    if !status.success() && !stop_signal.load(Ordering::SeqCst) {
        return Err(anyhow!("sox terminó con error: {status}"));
    }

    Ok(())
}
