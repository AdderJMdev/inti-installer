//! Ejecución de comandos con elevación opcional (`pkexec`) y streaming de salida.

use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, Sender};
use std::thread;
use std::time::Duration;

use crate::error::{Error, Result};
use crate::progress::ProgressEvent;

/// Un paso de instalación: un comando con argumentos y si necesita root.
#[derive(Debug, Clone)]
pub struct Step {
    pub program: String,
    pub args: Vec<String>,
    pub needs_root: bool,
    pub label: String,
}

/// Busca un ejecutable en el `PATH`.
pub fn which(name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(name);
        if candidate.is_file() && is_executable(&candidate) {
            return Some(candidate);
        }
    }
    None
}

/// Indica si una herramienta está disponible en el `PATH`.
pub fn find_tool(name: &str) -> bool {
    which(name).is_some()
}

fn is_executable(path: &std::path::Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path)
            .map(|m| m.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        path.is_file()
    }
}

/// Captura la salida combinada de un comando si termina con éxito.
pub fn capture(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program).args(args).output().ok()?;
    if out.status.success() {
        Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        None
    }
}

/// Ejecuta un paso, emitiendo eventos de progreso. Bloquea hasta terminar.
pub fn run_step(step: &Step, on_event: &mut dyn FnMut(ProgressEvent)) -> Result<()> {
    on_event(ProgressEvent::Started(step.label.clone()));

    let mut cmd = build_command(step);
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());

    let mut child = cmd.spawn().map_err(|e| {
        Error::Other(format!(
            "no se pudo ejecutar '{}': {}",
            step.program, e
        ))
    })?;

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let (tx, rx) = channel::<String>();
    if let Some(out) = stdout {
        spawn_reader(out, tx.clone());
    }
    if let Some(err) = stderr {
        spawn_reader(err, tx.clone());
    }
    drop(tx);

    // Drena la salida hasta que se cierren los hilos y el hijo termine.
    loop {
        match rx.recv() {
            Ok(line) => emit_line(&line, on_event),
            Err(_) => match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) => thread::sleep(Duration::from_millis(20)),
                Err(e) => return Err(Error::Io(e)),
            },
        }
    }

    let status = child.wait().map_err(Error::Io)?;
    if status.success() {
        Ok(())
    } else {
        Err(Error::CommandFailed {
            program: step.program.clone(),
            code: status.code().unwrap_or(-1),
            message: step.label.clone(),
        })
    }
}

fn build_command(step: &Step) -> Command {
    if step.needs_root {
        let mut cmd = Command::new("pkexec");
        cmd.arg(&step.program);
        for a in &step.args {
            cmd.arg(a);
        }
        cmd
    } else {
        let mut cmd = Command::new(&step.program);
        for a in &step.args {
            cmd.arg(a);
        }
        cmd
    }
}

fn spawn_reader(read: impl Read + Send + 'static, tx: Sender<String>) {
    thread::spawn(move || {
        for line in BufReader::new(read).lines().map_while(|r| r.ok()) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
}

fn emit_line(line: &str, on_event: &mut dyn FnMut(ProgressEvent)) {
    let clean = strip_ansi(line);
    let trimmed = clean.trim();
    if trimmed.is_empty() {
        return;
    }
    on_event(ProgressEvent::Message(clean.clone()));
    if let Some(pct) = extract_percent(&clean) {
        on_event(ProgressEvent::Percent(pct));
    }
}

/// Elimina secuencias de escape ANSI (colores, cursores) de una línea.
pub fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            if chars.peek() == Some(&'[') {
                chars.next();
                while let Some(&n) = chars.peek() {
                    chars.next();
                    if n.is_ascii_alphabetic() {
                        break;
                    }
                }
            } else {
                chars.next();
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Extrae un porcentaje (última aparición de `NN%`) de una línea, si lo hay.
pub fn extract_percent(s: &str) -> Option<f64> {
    let bytes = s.as_bytes();
    for i in (0..bytes.len()).rev() {
        if bytes[i] == b'%' {
            let mut j = i;
            while j > 0 && bytes[j - 1].is_ascii_digit() {
                j -= 1;
            }
            if j < i {
                if let Ok(v) = s[j..i].parse::<f64>() {
                    if (0.0..=100.0).contains(&v) {
                        return Some(v);
                    }
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_ansi() {
        assert_eq!(strip_ansi("\x1b[1;32mhola\x1b[0m"), "hola");
    }

    #[test]
    fn extracts_percent() {
        assert_eq!(extract_percent("Descargando... 42%"), Some(42.0));
        assert_eq!(extract_percent("hola mundo"), None);
        assert_eq!(extract_percent("123% done"), None); // >100 no es un progreso válido
    }
}
